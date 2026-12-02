use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use swichy_core::audio::export_audio;
use swichy_core::error::{redact_secrets, CoreError};
use swichy_core::models::{
    ApiKeyRecord, AppSettings, CandidateSlot, ExportFormat, GenerationDetail, GenerationRequest,
    GenerationSummary, HealthStatus, PreflightResult, ProviderId, QuotaSnapshot, VoiceInfo,
    VoiceParams,
};
use swichy_core::orchestrator::Orchestrator;
use swichy_core::providers::gemini::DEFAULT_GEMINI_MODEL;
use swichy_core::providers::SynthesizeChunkRequest;
use swichy_core::secrets::SecretManager;
use swichy_core::text::propose_export_filename;
use tauri::State;
use tauri_plugin_opener::OpenerExt;

pub struct AppState {
    pub orch: Orchestrator,
}

#[derive(Serialize)]
pub struct BootstrapState {
    pub settings: AppSettings,
    pub edge_health: HealthStatus,
    pub keys: Vec<ApiKeyRecord>,
    pub quota: Option<QuotaSnapshot>,
    pub history: Vec<GenerationSummary>,
    pub secret_mode: swichy_core::secrets::SecretMode,
}

#[derive(Deserialize)]
pub struct SaveApiKeyInput {
    pub nickname: String,
    pub project_label: String,
    pub model_id: String,
    pub raw_key: String,
}

#[derive(Serialize)]
pub struct SaveApiKeyResponse {
    pub key: ApiKeyRecord,
    pub keychain_unavailable: bool,
    pub message: Option<String>,
}

fn map_err(e: CoreError, state: &AppState) -> String {
    let secrets = state.orch.secrets().known_secrets_for_redaction();
    redact_secrets(&e.to_string(), &secrets)
}

#[tauri::command]
pub async fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapState, String> {
    let settings = state.orch.storage().load_settings().map_err(|e| map_err(e, &state))?;
    let edge_health = state.orch.edge_provider().health().await;
    let keys = state.orch.storage().list_api_keys().map_err(|e| map_err(e, &state))?;
    let quota = if let Some(first) = keys.first() {
        state
            .orch
            .quota()
            .snapshot(&first.project_label, &first.model_id, None)
            .ok()
    } else {
        None
    };
    let history = state.orch.storage().list_history(50).map_err(|e| map_err(e, &state))?;
    let secret_mode = state.orch.secrets().current_mode();
    Ok(BootstrapState {
        settings,
        edge_health,
        keys,
        quota,
        history,
        secret_mode,
    })
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    state
        .orch
        .storage()
        .save_settings(&settings)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn check_edge_health(state: State<'_, AppState>) -> Result<HealthStatus, String> {
    Ok(state.orch.edge_provider().health().await)
}

#[tauri::command]
pub async fn list_voices(state: State<'_, AppState>) -> Result<Vec<VoiceInfo>, String> {
    let mut voices = state
        .orch
        .edge_provider()
        .list_voices()
        .await
        .unwrap_or_default();
    if let Ok(g_voices) = state.orch.gemini_provider().list_voices().await {
        voices.extend(g_voices);
    }
    Ok(voices)
}

#[tauri::command]
pub async fn set_secret_mode_session(state: State<'_, AppState>) -> Result<(), String> {
    state.orch.secrets().set_session_only_mode();
    Ok(())
}

#[tauri::command]
pub async fn unlock_password_vault(
    state: State<'_, AppState>,
    password: String,
) -> Result<(), String> {
    state
        .orch
        .secrets()
        .unlock_or_init_password_vault(&password)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn list_api_keys(state: State<'_, AppState>) -> Result<Vec<ApiKeyRecord>, String> {
    state
        .orch
        .storage()
        .list_api_keys()
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn save_api_key(
    state: State<'_, AppState>,
    input: SaveApiKeyInput,
) -> Result<SaveApiKeyResponse, String> {
    let raw = input.raw_key.trim();
    if raw.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let keychain_ref = format!("gemini_{id}");

    if let Err(CoreError::KeychainUnavailable(reason)) =
        state.orch.secrets().store_secret(&keychain_ref, raw)
    {
        return Ok(SaveApiKeyResponse {
            key: ApiKeyRecord {
                id,
                provider: ProviderId::Gemini,
                nickname: input.nickname,
                project_label: input.project_label,
                keychain_ref,
                masked_preview: SecretManager::mask_key(raw),
                model_id: if input.model_id.trim().is_empty() {
                    DEFAULT_GEMINI_MODEL.into()
                } else {
                    input.model_id
                },
                lite_khmer_verified: false,
                last_tested_at: None,
                last_test_ok: None,
                last_test_message: None,
                created_at: chrono::Utc::now().to_rfc3339(),
            },
            keychain_unavailable: true,
            message: Some(reason),
        });
    }

    let rec = ApiKeyRecord {
        id,
        provider: ProviderId::Gemini,
        nickname: if input.nickname.trim().is_empty() {
            "Gemini Key".into()
        } else {
            input.nickname.trim().into()
        },
        project_label: if input.project_label.trim().is_empty() {
            "default".into()
        } else {
            input.project_label.trim().into()
        },
        keychain_ref,
        masked_preview: SecretManager::mask_key(raw),
        model_id: if input.model_id.trim().is_empty() {
            DEFAULT_GEMINI_MODEL.into()
        } else {
            input.model_id.trim().into()
        },
        lite_khmer_verified: false,
        last_tested_at: None,
        last_test_ok: None,
        last_test_message: None,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    state
        .orch
        .storage()
        .upsert_api_key(&rec)
        .map_err(|e| map_err(e, &state))?;
    Ok(SaveApiKeyResponse {
        key: rec,
        keychain_unavailable: false,
        message: None,
    })
}

#[tauri::command]
pub async fn test_api_key(
    state: State<'_, AppState>,
    key_id: String,
    khmer_check: Option<bool>,
) -> Result<ApiKeyRecord, String> {
    let mut rec = state
        .orch
        .storage()
        .get_api_key(&key_id)
        .map_err(|e| map_err(e, &state))?
        .ok_or_else(|| "API key not found.".to_string())?;

    let raw_key = state
        .orch
        .secrets()
        .get_secret(&rec.keychain_ref)
        .map_err(|e| map_err(e, &state))?;

    let test_text = if khmer_check.unwrap_or(false) {
        "សួស្តី។ នេះជាការសាកល្បងភាសាខ្មែរ។"
    } else {
        "Hello, this is a key test."
    };

    let tmp_path = state
        .orch
        .storage()
        .app_data_dir()
        .join("audio")
        .join("chunks")
        .join(format!("keytest_{}.wav", uuid::Uuid::new_v4()));

    state
        .orch
        .quota()
        .record_gemini_request_sent(
            &rec.project_label,
            &rec.model_id,
            "key_test",
            test_text.chars().count(),
            None,
        )
        .map_err(|e| map_err(e, &state))?;

    let res = state
        .orch
        .gemini_provider()
        .synthesize_chunk(&SynthesizeChunkRequest {
            text: test_text.into(),
            voice_id: "Kore".into(),
            model: Some(rec.model_id.clone()),
            params: VoiceParams::default(),
            output_path: tmp_path.clone(),
            api_key: Some(raw_key),
        })
        .await;
    let _ = std::fs::remove_file(&tmp_path);

    let now = chrono::Utc::now().to_rfc3339();
    rec.last_tested_at = Some(now);
    match res {
        Ok(_) => {
            rec.last_test_ok = Some(true);
            rec.last_test_message = Some("Key works and returned audio.".into());
            if khmer_check.unwrap_or(false) {
                rec.lite_khmer_verified = true;
            }
        }
        Err(err) => {
            rec.last_test_ok = Some(false);
            rec.last_test_message = Some(err.message);
        }
    }
    state
        .orch
        .storage()
        .upsert_api_key(&rec)
        .map_err(|e| map_err(e, &state))?;
    Ok(rec)
}

#[tauri::command]
pub async fn delete_api_key(state: State<'_, AppState>, key_id: String) -> Result<(), String> {
    if let Some(rec) = state
        .orch
        .storage()
        .get_api_key(&key_id)
        .map_err(|e| map_err(e, &state))?
    {
        let _ = state.orch.secrets().delete_secret(&rec.keychain_ref);
    }
    state
        .orch
        .storage()
        .delete_api_key(&key_id)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn get_quota_status(
    state: State<'_, AppState>,
    project_label: String,
    model: String,
) -> Result<QuotaSnapshot, String> {
    state
        .orch
        .quota()
        .snapshot(&project_label, &model, None)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn set_daily_limit(
    state: State<'_, AppState>,
    project_label: String,
    model: String,
    limit: u32,
) -> Result<QuotaSnapshot, String> {
    state
        .orch
        .quota()
        .set_user_daily_limit(&project_label, &model, limit)
        .map_err(|e| map_err(e, &state))?;
    state
        .orch
        .quota()
        .snapshot(&project_label, &model, None)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn set_used_count(
    state: State<'_, AppState>,
    project_label: String,
    model: String,
    used: u32,
) -> Result<QuotaSnapshot, String> {
    state
        .orch
        .quota()
        .set_manual_used_count(&project_label, &model, used, chrono::Utc::now())
        .map_err(|e| map_err(e, &state))?;
    state
        .orch
        .quota()
        .snapshot(&project_label, &model, None)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn preflight_generation(
    state: State<'_, AppState>,
    request: GenerationRequest,
) -> Result<PreflightResult, String> {
    state
        .orch
        .preflight_generation(&request)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn start_generation(
    state: State<'_, AppState>,
    request: GenerationRequest,
) -> Result<GenerationDetail, String> {
    state
        .orch
        .start_generation(request)
        .await
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn cancel_generation(
    state: State<'_, AppState>,
    generation_id: String,
) -> Result<(), String> {
    state.orch.cancel_generation(&generation_id);
    Ok(())
}

#[tauri::command]
pub async fn retry_candidate(
    state: State<'_, AppState>,
    generation_id: String,
    slot: CandidateSlot,
    bypass_cache: Option<bool>,
) -> Result<GenerationDetail, String> {
    state
        .orch
        .retry_candidate(&generation_id, slot, bypass_cache.unwrap_or(false))
        .await
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn resume_generation(
    state: State<'_, AppState>,
    generation_id: String,
) -> Result<GenerationDetail, String> {
    state
        .orch
        .resume_generation(&generation_id)
        .await
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn choose_candidate(
    state: State<'_, AppState>,
    generation_id: String,
    slot: CandidateSlot,
) -> Result<(), String> {
    state
        .orch
        .storage()
        .choose_candidate(&generation_id, slot)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<GenerationSummary>, String> {
    state
        .orch
        .storage()
        .list_history(limit.unwrap_or(100))
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn load_generation(
    state: State<'_, AppState>,
    generation_id: String,
) -> Result<Option<GenerationDetail>, String> {
    state
        .orch
        .storage()
        .get_generation(&generation_id)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn delete_generation(
    state: State<'_, AppState>,
    generation_id: String,
) -> Result<(), String> {
    state
        .orch
        .storage()
        .delete_generation(&generation_id)
        .map_err(|e| map_err(e, &state))
}

#[tauri::command]
pub async fn propose_filename(text: String) -> Result<String, String> {
    Ok(propose_export_filename(&text))
}

#[tauri::command]
pub async fn export_candidate(
    state: State<'_, AppState>,
    generation_id: String,
    slot: CandidateSlot,
    format: ExportFormat,
    target_path: String,
    overwrite: Option<bool>,
) -> Result<String, String> {
    let detail = state
        .orch
        .storage()
        .get_generation(&generation_id)
        .map_err(|e| map_err(e, &state))?
        .ok_or_else(|| "Generation not found".to_string())?;
    let cand = match slot {
        CandidateSlot::A => detail.candidate_a,
        CandidateSlot::B => detail.candidate_b,
    };
    let src = cand
        .audio_path
        .ok_or_else(|| "Candidate audio is not ready yet.".to_string())?;
    let dst = PathBuf::from(&target_path);
    export_audio(
        PathBuf::from(&src).as_path(),
        &dst,
        format,
        overwrite.unwrap_or(false),
    )
    .map_err(|e| map_err(e, &state))?;

    state
        .orch
        .storage()
        .record_export(&cand.id, format, &target_path)
        .map_err(|e| map_err(e, &state))?;
    Ok(target_path)
}

#[tauri::command]
pub async fn read_audio_base64(
    state: State<'_, AppState>,
    audio_path: String,
) -> Result<String, String> {
    // Restrict strictly to app_data_dir/audio
    let allowed_root = state.orch.storage().app_data_dir().join("audio");
    let canonical_root = std::fs::canonicalize(&allowed_root).map_err(|e| e.to_string())?;
    let canonical_target = std::fs::canonicalize(&audio_path).map_err(|e| e.to_string())?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err("Access denied outside app audio directory.".into());
    }
    let bytes = std::fs::read(&canonical_target).map_err(|e| e.to_string())?;
    Ok(BASE64.encode(bytes))
}

#[tauri::command]
pub async fn reveal_in_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn copy_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let health = state.orch.edge_provider().health().await;
    let settings = state
        .orch
        .storage()
        .load_settings()
        .map_err(|e| map_err(e, &state))?;
    let keys = state
        .orch
        .storage()
        .list_api_keys()
        .map_err(|e| map_err(e, &state))?;
    let secrets = state.orch.secrets().known_secrets_for_redaction();

    let report = serde_json::json!({
        "app_version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "edge_health": health,
        "ui_language": settings.ui_language,
        "keys_configured": keys.len(),
    });
    Ok(redact_secrets(
        &serde_json::to_string_pretty(&report).unwrap_or_default(),
        &secrets,
    ))
}
