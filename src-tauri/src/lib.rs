pub mod commands;

use commands::AppState;
use std::sync::Arc;
use swichy_core::orchestrator::Orchestrator;
use swichy_core::providers::edge::{EdgeProvider, EdgeRunnerConfig};
use swichy_core::providers::gemini::GeminiProvider;
use swichy_core::secrets::SecretManager;
use swichy_core::storage::Storage;
use tauri::{Emitter, Manager};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("resolve app data dir");
            let storage = Storage::open(&app_data_dir).expect("open sqlite storage");
            let _ = storage.recover_interrupted_jobs();

            if let Ok(settings) = storage.load_settings() {
                let _ = storage.purge_expired_history(settings.retention_days);
            }

            let secrets = SecretManager::new(&app_data_dir);
            let workspace_hint = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .map(|p| p.to_path_buf());
            let edge = Arc::new(EdgeProvider::new(EdgeRunnerConfig::auto_detect(
                workspace_hint.as_ref(),
            )));
            let gemini = Arc::new(GeminiProvider::default_production());
            let orch = Orchestrator::new(storage, secrets, edge, gemini);

            let mut rx = orch.subscribe_events();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(ev) = rx.recv().await {
                    let _ = handle.emit("swichy://core-event", &ev);
                }
            });

            app.manage(AppState { orch });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::update_settings,
            commands::check_edge_health,
            commands::list_voices,
            commands::set_secret_mode_session,
            commands::unlock_password_vault,
            commands::list_api_keys,
            commands::save_api_key,
            commands::test_api_key,
            commands::delete_api_key,
            commands::get_quota_status,
            commands::set_daily_limit,
            commands::set_used_count,
            commands::preflight_generation,
            commands::start_generation,
            commands::cancel_generation,
            commands::retry_candidate,
            commands::resume_generation,
            commands::choose_candidate,
            commands::list_history,
            commands::load_generation,
            commands::delete_generation,
            commands::propose_filename,
            commands::export_candidate,
            commands::read_audio_base64,
            commands::reveal_in_folder,
            commands::copy_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SWICHY TTS");
}
