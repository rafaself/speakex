mod app_data;
mod app_settings;
mod commands;
pub mod history_database;
pub mod history_repository;
#[cfg(target_os = "linux")]
mod linux_portal;
mod live_preview;
mod notifications;
pub mod recorder;
mod recording_audio;
mod recording_control;
mod recording_files;
mod recording_monitor;
mod recording_transcription;
pub mod secret_store;
pub mod shortcut;
mod shortcut_flow;
mod single_instance;
pub mod transcription;
pub mod tray;
#[cfg(target_os = "linux")]
mod wayland_dictation;
#[cfg(target_os = "linux")]
mod wayland_paste;

use recorder::RecorderService;
use recording_monitor::RecordingMonitor;
use recording_transcription::RecordingTranscription;
use secret_store::SecretStoreService;
use shortcut::ShortcutService;
use single_instance::SingleInstance;
use std::io;
use tauri::{Manager, WindowEvent};
use transcription::providers::{register_providers, LocalWhisperProvider, WhisperModels};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    let builder = if shortcut::uses_wayland_portal() {
        builder
    } else {
        builder.plugin(tauri_plugin_global_shortcut::Builder::new().build())
    };
    let app = builder
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Focused(false))
                && window.label() == tray::MAIN_WINDOW_LABEL
            {
                if let Some(service) = window.try_state::<ShortcutService>() {
                    service.set_capture_active(false);
                }
            }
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
            app.manage(commands::history::HistoryAudio::new(pending_dir.clone()));
            app.manage(RecorderService::new(pending_dir));
            let secret_store = SecretStoreService::new();
            let models = WhisperModels::new(app_data);
            let whisper = LocalWhisperProvider::new(models.clone());
            let transcription_service =
                register_providers(&secret_store, history_database.clone(), whisper.clone());
            app.manage(whisper);
            app.manage(models);
            app.manage(RecordingTranscription::new(
                transcription_service.clone(),
                history_repository::HistoryRepository::new(history_database),
                app.handle().clone(),
            ));
            app.manage(transcription_service);
            app.manage(secret_store);
            app.manage(tray::AppExitState::default());
            app.manage(ShortcutService::default());
            #[cfg(target_os = "linux")]
            app.manage(wayland_paste::WaylandPaste::default());
            app.manage(RecordingMonitor::default());
            tray::initialize(app.handle()).map_err(io::Error::other)?;
            shortcut::initialize(app.handle()).map_err(io::Error::other)?;
            RecordingMonitor::start(app.handle())?;

            Ok(())
        })
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            commands::history::get_history,
            commands::history::get_transcription,
            commands::history::get_history_audio,
            commands::history::delete_transcription,
            commands::history::clear_history,
            commands::history::get_error_logs,
            commands::history::clear_error_logs,
            commands::history::create_error_log,
            commands::recording::list_recording_input_devices,
            commands::recording::start_recording,
            commands::recording::get_recording_status,
            commands::recording::set_recording_meter_enabled,
            commands::recording::get_completed_recording,
            commands::recording::stop_recording,
            commands::recording::cancel_recording,
            commands::recording::discard_completed_recording,
            commands::settings::load_app_settings,
            commands::settings::save_app_settings,
            commands::settings::get_auto_paste_permission,
            commands::settings::request_auto_paste_permission,
            commands::settings::get_recording_shortcut_status,
            commands::settings::test_recording_shortcut,
            commands::settings::cancel_recording_shortcut_test,
            commands::settings::apply_recording_shortcut,
            commands::settings::set_recording_shortcut_capture_active,
            commands::settings::list_transcription_providers,
            commands::settings::save_provider_api_key,
            commands::settings::get_transcription_provider_readiness,
            commands::settings::install_whisper_model,
            commands::settings::clear_provider_api_key,
            commands::transcription::copy_transcript,
            commands::transcription::run_completed_recording_transcription,
            commands::transcription::get_completed_transcription_status
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    // Entering Tauri's event loop creates the window and runs setup.
    let Some(instance) = app
        .path()
        .app_data_dir()
        .map_err(io::Error::other)
        .and_then(|path| SingleInstance::claim(&path))
        .expect("could not claim the SpeakeX instance")
    else {
        return;
    };
    app.manage(instance);

    app.run(|app, event| match event {
        tauri::RunEvent::Exit => app.state::<RecordingMonitor>().stop(),
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            let _ = tray::show_main_window(app);
        }
        _ => {}
    });
}
