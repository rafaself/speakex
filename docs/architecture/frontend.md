# Frontend Architecture

SpeakeX uses SvelteKit with a static SPA build for the Tauri WebView. Native commands, events, and window controls go through `src/lib/native/`.

## Boundaries

- `src/routes/` composes the workspace, connects Recorder and Settings, and owns navigation and window controls.
- `src/lib/features/` owns recording, settings, history, and logs orchestration and presentation helpers.
- `src/lib/components/` renders the workspace and exposes actions through props.
- `src/lib/native/` owns Tauri invokes and event subscriptions.
- `src/lib/settings/` defines and normalizes the settings contract.

The route creates one Settings model and one Recorder model per workspace. Settings owns the preferences draft, provider catalog and readiness, and shortcut setup. Recorder consumes read-only preferences and owns the active recording, microphone discovery, completed transcription, and editable transcript. Views receive derived props and events for changes. Download progress and transcript edits stay with their models across navigation.

Settings applies defaults when loading missing preferences. Changes are saved through the native Settings adapter.

Settings gets the provider catalog and readiness from Rust. The selected provider determines which setup controls Settings displays. The recording controller sends session IDs with explicit actions for transcribing, switching providers, or retrying local steps. Audio paths are display metadata. The recording pane shows provider cleanup and local persistence warnings alongside the transcript. Its local retry uses the existing recording ID so the backend can finish saving or cleaning up without another upload. Keyboard focus gives users access to the capture control. Activating the control starts recording.

The Settings microphone picker displays the inputs published by Rust and saves the user's preference. Rust resolves that preference on every recording start. When the saved input is disconnected, Settings names the temporary replacement. SpeakeX returns to the saved microphone when it reconnects, and the recording control is disabled while there are no inputs.

The app rail opens Recorder, History, and Settings. Settings keeps its section list visible at the 800 × 600 minimum window size and scrolls the selected detail pane independently. Settings opens on Transcription on the first visit and remembers the last section for the current session. The Recorder’s provider setup link opens Transcription directly. Diagnostics is a Settings section.

History opens with the latest 20 saved recordings. **Show older recordings** reveals the next group. Each row opens the full transcript and its metadata, copies the full text, and plays retained audio when available. Row actions include deleting the entry, and the History actions menu can clear the list. Playback stops when leaving History.

Settings search uses static section labels, control labels, help text, and keywords from `src/lib/features/settings/navigation.ts`. Selecting a result opens the section and focuses the control when available or the section heading otherwise. Setting values, API keys, and diagnostic logs stay out of the search index.

Settings uses shared groups and rows to align labels, descriptions, and controls. The provider, model, language, microphone, and theme pickers use the same select as First steps. In Settings the trigger fits its value. First steps stretches it to the form width. The menu stays inside the scrolling pane, lets users type to jump to an option, and restores focus to the trigger after selection or Escape.

Preferences uses the shared switch for saved on/off settings. Shortcuts and First steps share the dictation delivery control, and Settings, First steps, and Recorder use the same key badge for recording shortcuts. Compact action buttons and the API key input use the shared control palette.

Settings → Appearance switches the whole workspace between Light and Dark. Dark is the default. The WebView remembers the selection locally, and components share palette variables from `src/app.css`. Both navigation sidebars use gray hover and selected fills, a visible keyboard focus outline, and a filled icon for the current item. Primary actions use foreground and background contrast. Warning, error, and success colors retain their meanings.

The Recorder puts setup in the action area until the selected provider is ready. It can install the selected Whisper model directly or open a provider-specific API key dialog. Both use the Settings workspace's existing installer and keychain actions. Rust checks the saved provider and microphone when capture starts. If provider setup changes, the UI refreshes its readiness display. An active recording can still be stopped if provider readiness changes.

First steps fills the application content area on first launch and can be reopened from Settings → Preferences. Its three screens share Settings and Recorder workspaces for the provider catalog, Whisper downloads, keychain, microphone selection, recording, and global shortcuts. A test uses the regular recording and transcription pipeline and shows the result in place. Native preferences remain the source of truth. The WebView stores the current step, whether a test produced a transcript, and whether setup was deferred or completed. Reopening setup checks provider readiness before restoring a later step. Shortcut testing and external transcript delivery use the same controls and native permission flow as Settings.

The Recorder subscribes to native session, device, and shortcut-transcription updates and loads an initial snapshot. While the Recorder is visible, it uses native elapsed time and input peaks to render the small timer and background wave. The wave settles during silence and stays still when reduced motion is enabled. The transcript editor holds its draft across navigation and copies the edited text explicitly. History refreshes when a shortcut transcript is saved, including while the History view is open.

Recordings started in Recorder with Local Whisper show the three latest completed phrases and a live draft of the current phrase. New draft updates replace the previous draft, with tentative words shown in muted text. Each update belongs to a recording session. The preview clears when the session ends, and a slow or unavailable preview leaves **Stop and transcribe** available for the full recording.

If a shortcut transcript fails to save, the main workspace shows a warning that reports the clipboard outcome and links back to Recorder. The desktop notification carries the same warning while SpeakeX is inactive. **Retry local save** uses the completed transcript, and a successful retry clears the warning for that recording.

Settings can test an active global shortcut from another app. Rust consumes the activation while the test is waiting, and Settings reports success when the main window is out of focus. Leaving Shortcuts cancels the test.

On Wayland, **Enable global shortcut** opens the desktop’s shortcut setup. Settings displays the assigned combination and updates when the desktop remaps it or ends the session.

**Transcript outside SpeakeX** defaults to **Insert automatically**. **Clipboard only** copies the completed shortcut transcript for manual paste. On Wayland the control shows when keyboard access is required and offers **Allow keyboard access**. The full shortcut transcript is copied in both modes, independently of the **Auto-copy transcript** preference for Recorder.

## Tests

Feature tests live beside their controllers and presenters. `src/integration/page.integration.test.ts` exercises the composed workspace, including local-only recording, provider selection, explicit resubmission, warnings, and local retry. The Tauri WebView and CSP need a native smoke test in addition to the JavaScript suite.
