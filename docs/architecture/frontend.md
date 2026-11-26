# Frontend Architecture

SpeakEx uses SvelteKit with a static SPA build for the Tauri WebView. Native commands, events, and window controls go through `src/lib/native/`.

## Boundaries

- `src/routes/` composes the workspace and connects stores to feature controllers.
- `src/lib/features/` owns recording, settings, history, and logs orchestration and presentation helpers.
- `src/lib/components/` renders the workspace and exposes actions through props.
- `src/lib/native/` owns Tauri invokes and event subscriptions.
- `src/lib/stores/` and `src/lib/settings/` own shared UI state and normalized settings.

Settings gets the provider catalog and readiness from Rust. The selected provider determines which setup controls Settings displays. The recording controller sends session IDs with explicit actions for transcribing, switching providers, or retrying local steps. Audio paths are display metadata. The recording pane shows provider cleanup and local persistence warnings alongside the transcript. Its local retry uses the existing recording ID so the backend can finish saving or cleaning up without another upload. Keyboard focus gives users access to the capture control. Activating the control starts recording.

The Settings microphone picker shows connected inputs and selects the one SpeakEx will use for the next recording. When the saved input is disconnected, Settings names the temporary replacement. SpeakEx returns to the saved microphone when it reconnects, and the recording control is disabled while there are no inputs.

Recorder, History, and Settings are the primary destinations. Settings links to Diagnostics. The recorder keeps the start and stop control in the same position and displays elapsed time and peak levels reported by the native recorder. The transcript editor holds its draft across navigation and copies the edited text explicitly. History follows the configured transcription save preferences.

Settings can test an active global shortcut from another app. Rust consumes the activation while the test is waiting, and Settings reports success when the main window is out of focus. Leaving Settings cancels the test.

On Wayland, **Enable global shortcut** opens the desktop’s shortcut setup. Settings displays the assigned combination and updates when the desktop remaps it or ends the session.

## Tests

Feature tests live beside their controllers and presenters. `src/integration/page.integration.test.ts` exercises the composed workspace, including local-only recording, provider selection, explicit resubmission, warnings, and local retry. The Tauri WebView and CSP need a native smoke test in addition to the JavaScript suite.
