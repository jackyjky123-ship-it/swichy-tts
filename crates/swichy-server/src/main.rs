use axum::{
    extract::{Path as AxumPath, State},
    http::{header, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Json,
    },
    routing::{delete, get, post},
    Router,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use std::{convert::Infallible, path::PathBuf, sync::Arc};
use swichy_core::{
    audio::export_audio,
    error::{redact_secrets, CoreError},
    models::{
        ApiKeyRecord, AppSettings, CandidateSlot, ExportFormat, GenerationDetail,
        GenerationRequest, GenerationSummary, HealthStatus, PreflightResult, ProviderId,
        QuotaSnapshot, VoiceInfo, VoiceParams,
    },
    orchestrator::Orchestrator,
    providers::{
        edge::{EdgeProvider, EdgeRunnerConfig},
        gemini::{GeminiProvider, DEFAULT_GEMINI_MODEL},
        SynthesizeChunkRequest,
    },
    secrets::{SecretManager, SecretMode},
    storage::Storage,
    text::propose_export_filename,
};
use tokio_stream::{wrappers::BroadcastStream, StreamExt};

#[derive(Clone)]
struct ServerState {
    orch: Orchestrator,
    exports_dir: PathBuf,
}

#[derive(Serialize)]
struct BootstrapState {
    settings: AppSettings,
    edge_health: HealthStatus,
    keys: Vec<ApiKeyRecord>,
    quota: Option<QuotaSnapshot>,
    history: Vec<GenerationSummary>,
    secret_mode: SecretMode,
}

#[derive(Deserialize)]
struct SaveApiKeyInput {
    nickname: String,
    project_label: String,
    model_id: String,
    raw_key: String,
}

#[derive(Serialize)]
struct SaveApiKeyResponse {
    key: ApiKeyRecord,
    keychain_unavailable: bool,
    message: Option<String>,
}

type ApiResult<T> = Result<Json<T>, (StatusCode, String)>;

fn map_err(e: CoreError, state: &ServerState) -> (StatusCode, String) {
    let secrets = state.orch.secrets().known_secrets_for_redaction();
    (
        StatusCode::BAD_REQUEST,
        redact_secrets(&e.to_string(), &secrets),
    )
}

async fn get_bootstrap(State(state): State<ServerState>) -> ApiResult<BootstrapState> {
    let settings = state
        .orch
        .storage()
        .load_settings()
        .map_err(|e| map_err(e, &state))?;
    let edge_health = state.orch.edge_provider().health().await;
    let keys = state
        .orch
        .storage()
        .list_api_keys()
        .map_err(|e| map_err(e, &state))?;
    let quota = if let Some(first) = keys.first() {
        state
            .orch
            .quota()
            .snapshot(&first.project_label, &first.model_id, None)
            .ok()
    } else {
        None
    };
    let history = state
        .orch
        .storage()
        .list_history(50)
        .map_err(|e| map_err(e, &state))?;
    let secret_mode = state.orch.secrets().current_mode();
    Ok(Json(BootstrapState {
        settings,
        edge_health,
        keys,
        quota,
        history,
        secret_mode,
    }))
}

async fn update_settings(
    State(state): State<ServerState>,
    Json(settings): Json<AppSettings>,
) -> ApiResult<()> {
    state
        .orch
        .storage()
        .save_settings(&settings)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(()))
}

async fn check_edge_health(State(state): State<ServerState>) -> ApiResult<HealthStatus> {
    Ok(Json(state.orch.edge_provider().health().await))
}

async fn list_voices(State(state): State<ServerState>) -> ApiResult<Vec<VoiceInfo>> {
    let mut voices = state
        .orch
        .edge_provider()
        .list_voices()
        .await
        .unwrap_or_default();
    if let Ok(g_voices) = state.orch.gemini_provider().list_voices().await {
        voices.extend(g_voices);
    }
    Ok(Json(voices))
}

async fn set_secret_mode_session(State(state): State<ServerState>) -> ApiResult<()> {
    state.orch.secrets().set_session_only_mode();
    Ok(Json(()))
}

#[derive(Deserialize)]
struct PasswordInput {
    password: String,
}

async fn unlock_vault(
    State(state): State<ServerState>,
    Json(body): Json<PasswordInput>,
) -> ApiResult<()> {
    state
        .orch
        .secrets()
        .unlock_or_init_password_vault(&body.password)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(()))
}

async fn save_api_key(
    State(state): State<ServerState>,
    Json(input): Json<SaveApiKeyInput>,
) -> ApiResult<SaveApiKeyResponse> {
    let raw = input.raw_key.trim();
    if raw.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "API key cannot be empty.".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let keychain_ref = format!("gemini_{id}");
    let model_id = if input.model_id.trim().is_empty() {
        DEFAULT_GEMINI_MODEL.into()
    } else {
        input.model_id.trim().into()
    };

    if let Err(CoreError::KeychainUnavailable(reason)) =
        state.orch.secrets().store_secret(&keychain_ref, raw)
    {
        return Ok(Json(SaveApiKeyResponse {
            key: ApiKeyRecord {
                id,
                provider: ProviderId::Gemini,
                nickname: input.nickname,
                project_label: input.project_label,
                keychain_ref,
                masked_preview: SecretManager::mask_key(raw),
                model_id,
                lite_khmer_verified: false,
                last_tested_at: None,
                last_test_ok: None,
                last_test_message: None,
                created_at: chrono::Utc::now().to_rfc3339(),
            },
            keychain_unavailable: true,
            message: Some(reason),
        }));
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
        model_id,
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
    Ok(Json(SaveApiKeyResponse {
        key: rec,
        keychain_unavailable: false,
        message: None,
    }))
}

#[derive(Deserialize)]
struct TestKeyInput {
    key_id: String,
    khmer_check: Option<bool>,
}

async fn test_api_key(
    State(state): State<ServerState>,
    Json(body): Json<TestKeyInput>,
) -> ApiResult<ApiKeyRecord> {
    let mut rec = state
        .orch
        .storage()
        .get_api_key(&body.key_id)
        .map_err(|e| map_err(e, &state))?
        .ok_or((StatusCode::NOT_FOUND, "API key not found.".into()))?;
    let raw_key = state
        .orch
        .secrets()
        .get_secret(&rec.keychain_ref)
        .map_err(|e| map_err(e, &state))?;

    let test_text = if body.khmer_check.unwrap_or(false) {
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

    rec.last_tested_at = Some(chrono::Utc::now().to_rfc3339());
    match res {
        Ok(_) => {
            rec.last_test_ok = Some(true);
            rec.last_test_message = Some("Key works and returned audio.".into());
            if body.khmer_check.unwrap_or(false) {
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
    Ok(Json(rec))
}

async fn delete_api_key(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<()> {
    if let Some(rec) = state
        .orch
        .storage()
        .get_api_key(&id)
        .map_err(|e| map_err(e, &state))?
    {
        let _ = state.orch.secrets().delete_secret(&rec.keychain_ref);
    }
    state
        .orch
        .storage()
        .delete_api_key(&id)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct SetLimitInput {
    project_label: String,
    model: String,
    limit: u32,
}

async fn set_daily_limit(
    State(state): State<ServerState>,
    Json(body): Json<SetLimitInput>,
) -> ApiResult<QuotaSnapshot> {
    state
        .orch
        .quota()
        .set_user_daily_limit(&body.project_label, &body.model, body.limit)
        .map_err(|e| map_err(e, &state))?;
    let snap = state
        .orch
        .quota()
        .snapshot(&body.project_label, &body.model, None)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(snap))
}

#[derive(Deserialize)]
struct SetUsedInput {
    project_label: String,
    model: String,
    used: u32,
}

async fn set_used_count(
    State(state): State<ServerState>,
    Json(body): Json<SetUsedInput>,
) -> ApiResult<QuotaSnapshot> {
    state
        .orch
        .quota()
        .set_manual_used_count(&body.project_label, &body.model, body.used, chrono::Utc::now())
        .map_err(|e| map_err(e, &state))?;
    let snap = state
        .orch
        .quota()
        .snapshot(&body.project_label, &body.model, None)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(snap))
}

async fn preflight(
    State(state): State<ServerState>,
    Json(request): Json<GenerationRequest>,
) -> ApiResult<PreflightResult> {
    let res = state
        .orch
        .preflight_generation(&request)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

async fn generate(
    State(state): State<ServerState>,
    Json(request): Json<GenerationRequest>,
) -> ApiResult<GenerationDetail> {
    let res = state
        .orch
        .start_generation(request)
        .await
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct GenIdInput {
    generation_id: String,
}

async fn cancel(
    State(state): State<ServerState>,
    Json(body): Json<GenIdInput>,
) -> ApiResult<()> {
    state.orch.cancel_generation(&body.generation_id);
    Ok(Json(()))
}

#[derive(Deserialize)]
struct RetryInput {
    generation_id: String,
    slot: CandidateSlot,
    bypass_cache: Option<bool>,
}

async fn retry(
    State(state): State<ServerState>,
    Json(body): Json<RetryInput>,
) -> ApiResult<GenerationDetail> {
    let res = state
        .orch
        .retry_candidate(
            &body.generation_id,
            body.slot,
            body.bypass_cache.unwrap_or(false),
        )
        .await
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

async fn resume(
    State(state): State<ServerState>,
    Json(body): Json<GenIdInput>,
) -> ApiResult<GenerationDetail> {
    let res = state
        .orch
        .resume_generation(&body.generation_id)
        .await
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct ChooseInput {
    generation_id: String,
    slot: CandidateSlot,
}

async fn choose(
    State(state): State<ServerState>,
    Json(body): Json<ChooseInput>,
) -> ApiResult<()> {
    state
        .orch
        .storage()
        .choose_candidate(&body.generation_id, body.slot)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(()))
}

async fn list_history(State(state): State<ServerState>) -> ApiResult<Vec<GenerationSummary>> {
    let res = state
        .orch
        .storage()
        .list_history(100)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

async fn load_generation(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<Option<GenerationDetail>> {
    let res = state
        .orch
        .storage()
        .get_generation(&id)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(res))
}

async fn delete_generation(
    State(state): State<ServerState>,
    AxumPath(id): AxumPath<String>,
) -> ApiResult<()> {
    state
        .orch
        .storage()
        .delete_generation(&id)
        .map_err(|e| map_err(e, &state))?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct ProposeInput {
    text: String,
}

async fn propose_filename(Json(body): Json<ProposeInput>) -> ApiResult<String> {
    Ok(Json(propose_export_filename(&body.text)))
}

#[derive(Deserialize)]
struct ExportInput {
    generation_id: String,
    slot: CandidateSlot,
    format: ExportFormat,
    target_path: String,
    overwrite: Option<bool>,
}

#[derive(Serialize)]
struct ExportOutput {
    saved_path: String,
    filename: String,
}

async fn export_handler(
    State(state): State<ServerState>,
    Json(body): Json<ExportInput>,
) -> ApiResult<ExportOutput> {
    let detail = state
        .orch
        .storage()
        .get_generation(&body.generation_id)
        .map_err(|e| map_err(e, &state))?
        .ok_or((StatusCode::NOT_FOUND, "Generation not found".into()))?;
    let cand = match body.slot {
        CandidateSlot::A => detail.candidate_a,
        CandidateSlot::B => detail.candidate_b,
    };
    let src = cand.audio_path.ok_or((
        StatusCode::BAD_REQUEST,
        "Candidate audio is not ready yet.".into(),
    ))?;

    let raw_name = std::path::Path::new(&body.target_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("swichy_audio.mp3")
        .to_string();
    let dst = state.exports_dir.join(&raw_name);

    export_audio(
        std::path::Path::new(&src),
        &dst,
        body.format,
        body.overwrite.unwrap_or(true),
    )
    .map_err(|e| map_err(e, &state))?;

    let dst_str = dst.to_string_lossy().to_string();
    state
        .orch
        .storage()
        .record_export(&cand.id, body.format, &dst_str)
        .map_err(|e| map_err(e, &state))?;

    Ok(Json(ExportOutput {
        saved_path: dst_str,
        filename: raw_name,
    }))
}

async fn download_export(
    State(state): State<ServerState>,
    AxumPath(filename): AxumPath<String>,
) -> impl IntoResponse {
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return (StatusCode::BAD_REQUEST, "Invalid filename").into_response();
    }
    let path = state.exports_dir.join(&filename);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let content_type = if filename.ends_with(".wav") {
                "audio/wav"
            } else {
                "audio/mpeg"
            };
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type.to_string()),
                    (
                        header::CONTENT_DISPOSITION,
                        format!("attachment; filename=\"{filename}\""),
                    ),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "Export not found").into_response(),
    }
}

#[derive(Deserialize)]
struct AudioPathInput {
    audio_path: String,
}

async fn read_audio_base64(
    State(state): State<ServerState>,
    Json(body): Json<AudioPathInput>,
) -> ApiResult<String> {
    let allowed_root = state.orch.storage().app_data_dir().join("audio");
    let canonical_root = std::fs::canonicalize(&allowed_root)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let canonical_target = std::fs::canonicalize(&body.audio_path)
        .map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err((
            StatusCode::FORBIDDEN,
            "Access denied outside app audio directory.".into(),
        ));
    }
    let bytes = std::fs::read(&canonical_target)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(BASE64.encode(bytes)))
}

async fn diagnostics(State(state): State<ServerState>) -> ApiResult<String> {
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
        "mode": "local_http_dev_server",
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "edge_health": health,
        "ui_language": settings.ui_language,
        "keys_configured": keys.len(),
    });
    Ok(Json(redact_secrets(
        &serde_json::to_string_pretty(&report).unwrap_or_default(),
        &secrets,
    )))
}

async fn sse_events(
    State(state): State<ServerState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let rx = state.orch.subscribe_events();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let json = serde_json::to_string(&ev).unwrap_or_default();
            Some(Ok(Event::default().data(json)))
        }
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[tokio::main]
async fn main() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let data_dir = repo_root.join(".swichy-dev-data");
    let exports_dir = data_dir.join("exports");
    std::fs::create_dir_all(&exports_dir).expect("create exports dir");

    let storage = Storage::open(&data_dir).expect("open dev sqlite storage");
    let _ = storage.recover_interrupted_jobs();

    let secrets = SecretManager::new(&data_dir);
    let edge = Arc::new(EdgeProvider::new(EdgeRunnerConfig::auto_detect(Some(
        &repo_root,
    ))));
    let gemini = Arc::new(GeminiProvider::default_production());
    let orch = Orchestrator::new(storage, secrets, edge, gemini);

    let state = ServerState { orch, exports_dir };

    let app = Router::new()
        .route("/api/bootstrap", get(get_bootstrap))
        .route("/api/settings", post(update_settings))
        .route("/api/edge_health", get(check_edge_health))
        .route("/api/voices", get(list_voices))
        .route("/api/secret_mode_session", post(set_secret_mode_session))
        .route("/api/unlock_vault", post(unlock_vault))
        .route("/api/keys", post(save_api_key))
        .route("/api/keys/test", post(test_api_key))
        .route("/api/keys/{id}", delete(delete_api_key))
        .route("/api/quota/limit", post(set_daily_limit))
        .route("/api/quota/used", post(set_used_count))
        .route("/api/preflight", post(preflight))
        .route("/api/generate", post(generate))
        .route("/api/cancel", post(cancel))
        .route("/api/retry", post(retry))
        .route("/api/resume", post(resume))
        .route("/api/choose", post(choose))
        .route("/api/history", get(list_history))
        .route("/api/generation/{id}", get(load_generation).delete(delete_generation))
        .route("/api/propose_filename", post(propose_filename))
        .route("/api/export", post(export_handler))
        .route("/api/download/{filename}", get(download_export))
        .route("/api/audio_base64", post(read_audio_base64))
        .route("/api/diagnostics", get(diagnostics))
        .route("/api/events", get(sse_events))
        .with_state(state);

    let addr = "127.0.0.1:3847";
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind 127.0.0.1:3847");
    println!("SWICHY TTS local core server listening on http://{addr}");
    axum::serve(listener, app).await.expect("serve axum");
}
