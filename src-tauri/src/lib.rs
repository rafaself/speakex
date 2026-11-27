mod app_settings;
mod commands;
mod gemini;
pub mod history_database;
pub mod history_repository;
mod local_whisper;
mod multipart_transcription;
mod notifications;
pub mod recorder;
mod recording_audio;
mod recording_files;
mod recording_transcription;
pub mod secret_store;
pub mod shortcut;
mod shortcut_flow;
pub mod transcription;
pub mod tray;
mod whisper_models;

use multipart_transcription::{MultipartEndpoint, MultipartTranscriptionProvider};
use recorder::RecorderService;
use recording_transcription::RecordingTranscription;
use secret_store::SecretStoreService;
use shortcut::ShortcutService;
use std::{io, sync::Arc};
use tauri::{Manager, WindowEvent};
use transcription::{ProviderId, TranscriptionProvider, TranscriptionService};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    let builder = if shortcut::uses_wayland_portal() {
        builder
    } else {
        builder.plugin(tauri_plugin_global_shortcut::Builder::new().build())
    };
    builder
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if tray::should_hide_on_close(window.label(), tray::is_quitting(window)) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            let history_database =
                history_database::initialize(app.handle()).map_err(io::Error::other)?;

            app.manage(history_database.clone());
            let app_data = app.path().app_data_dir().map_err(io::Error::other)?;
            let recordings_dir = app_data.join("recordings");

            let pending_dir = recording_files::prepare_recording_directory(&recordings_dir)?;
            app.manage(RecorderService::new(pending_dir));
            let secret_store = SecretStoreService::new();
            let provider = gemini::GeminiProvider::with_cleanup_recovery(
                secret_store.clone(),
                history_database.clone(),
            );
            provider.schedule_cleanup_recovery();
            let models = whisper_models::WhisperModels::new(app_data);
            let local_whisper = local_whisper::LocalWhisperProvider::new(models.clone());
            app.manage(models);
            let transcription_service = TranscriptionService::new([
                (
                    ProviderId::LocalWhisper,
                    Arc::new(local_whisper) as Arc<dyn TranscriptionProvider>,
                ),
                (
                    ProviderId::Gemini,
                    Arc::new(provider) as Arc<dyn TranscriptionProvider>,
                ),
                (
                    ProviderId::OpenAi,
                    Arc::new(MultipartTranscriptionProvider::new(
                        MultipartEndpoint::OpenAi,
                        secret_store.clone(),
                    )) as Arc<dyn TranscriptionProvider>,
                ),
                (
                    ProviderId::OpenRouter,
                    Arc::new(MultipartTranscriptionProvider::new(
                        MultipartEndpoint::OpenRouter,
                        secret_store.clone(),
                    )) as Arc<dyn TranscriptionProvider>,
                ),
            ]);
            app.manage(RecordingTranscription::new(
                transcription_service.clone(),
                history_repository::HistoryRepository::new(history_database),
                app.handle().clone(),
            ));
            app.manage(transcription_service);
            app.manage(secret_store);
            app.manage(tray::AppExitState::default());
            app.manage(ShortcutService::default());
            tray::initialize(app.handle()).map_err(io::Error::other)?;
            shortcut::initialize(app.handle()).map_err(io::Error::other)?;

            Ok(())
        })
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            commands::history::get_history,
            commands::history::get_transcription,
            commands::history::delete_transcription,
            commands::history::clear_history,
            commands::history::get_error_logs,
            commands::history::clear_error_logs,
            commands::history::create_error_log,
            commands::recording::list_recording_input_devices,
            commands::recording::start_recording,
            commands::recording::get_recording_status,
            commands::recording::stop_recording,
            commands::recording::cancel_recording,
            commands::recording::discard_completed_recording,
            commands::settings::load_app_settings,
            commands::settings::save_app_settings,
            commands::settings::get_recording_shortcut_status,
            commands::settings::test_recording_shortcut,
            commands::settings::cancel_recording_shortcut_test,
            commands::settings::apply_recording_shortcut,
            commands::settings::list_transcription_providers,
            commands::settings::save_provider_api_key,
            commands::settings::get_transcription_provider_readiness,
            commands::settings::install_whisper_model,
            commands::settings::clear_provider_api_key,
            commands::transcription::copy_transcript,
            commands::transcription::run_completed_recording_transcription,
            commands::transcription::get_completed_transcription_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
