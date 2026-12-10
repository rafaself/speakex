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

Settings gets the Whisper model catalog and readiness from Rust. The recording controller sends session IDs to transcribe or retry local save steps. Audio paths are display metadata. Recorder shows local persistence warnings alongside the transcript and uses the existing recording ID to retry those steps. Activating the microphone button starts recording.

The Settings microphone picker displays the inputs published by Rust and saves the user's preference. Rust resolves that preference on every recording start. When the saved input is disconnected, Settings names the temporary replacement. SpeakeX returns to the saved microphone when it reconnects, and the recording control is disabled while there are no inputs.

Audio input also offers a recording limit of 5, 10, 15, 30, or 60 minutes. Recorder displays the limit reported by the active session. A change in Settings applies to the next recording. After an automatic stop, Recorder indicates whether the time or file size limit was reached and offers transcription of the saved audio.

The app rail opens Recorder, History, and Settings. Settings keeps its section list visible at the 800 × 600 minimum window size and scrolls the selected detail pane independently. Settings opens on Transcription on the first visit and remembers the last section for the current session. The Local Whisper button in Recorder opens Transcription directly. Diagnostics is a Settings section.

History opens with the latest 20 saved recordings. When **Save history** is off, **Enable history and audio** turns on both retention preferences for future recordings through the shared Settings model. **Show older recordings** reveals the next group. Each row opens the full transcript and its metadata, copies the full text, and plays retained audio when available. Row actions include deleting the entry, and the History actions menu can clear the list. Playback stops when leaving History.

Settings search uses static section labels, control labels, help text, and keywords from `src/lib/features/settings/navigation.ts`. Selecting a result opens the section and focuses the control when available or the section heading otherwise. Setting values and diagnostic logs stay out of the search index.

Settings uses shared groups and rows to align labels, descriptions, and controls. The model, language, microphone, and theme pickers use the same select as First steps. In Settings the trigger fits its value. First steps stretches it to the form width. The menu stays inside the scrolling pane, lets users type to jump to an option, and restores focus to the trigger after selection or Escape.

Preferences uses the shared switch for saved on/off settings. Shortcuts and First steps share the dictation delivery control, and Settings, First steps, and Recorder use the same key badge for recording shortcuts. Compact action buttons use the shared control palette.

Settings → Appearance switches the whole workspace between Light and Dark. Dark is the default. The WebView remembers the selection locally, and components share palette variables from `src/app.css`. Both navigation sidebars use gray hover and selected fills, a visible keyboard focus outline, and a filled icon for the current item. Primary actions use foreground and background contrast. Warning, error, and success colors retain their meanings.

Recorder uses the Settings installer when the selected Whisper model is missing. Rust checks that the model and microphone are ready before starting a capture. If model readiness changes during capture, Stop still saves the completed audio for transcription.

First steps fills the application content area on first launch and can be reopened from Settings → Preferences. Its three screens share the Settings and Recorder workspaces for Whisper model selection and downloads, microphone selection, recording, and global shortcuts. A test uses the regular recording and transcription pipeline and shows the result in place. Native preferences remain the source of truth. The WebView stores the current step, whether a test produced a transcript, and whether setup was deferred or completed. Reopening setup checks model readiness before restoring a later step. Shortcut testing and external transcript delivery use the same controls and native permission flow as Settings.

Recorder subscribes to native session, device, and shortcut-transcription updates and loads an initial snapshot. During capture, it uses native elapsed time and input peaks to update the timer and input meter. History refreshes when a shortcut transcript is saved, including while History is open.

The transcript field stays above the microphone button throughout capture. It shows all completed phrases for the active session and a draft that is replaced as more speech arrives. The field follows new words at the end while preserving a user's selection or scroll position when reviewing earlier text. Stop keeps the live text visible while Whisper finalizes the full recording and then makes the same field editable. Discard clears the draft. The editor holds edits across navigation and copies the edited text explicitly.

If a shortcut transcript fails to save, the main workspace shows a warning that reports the clipboard outcome and links back to Recorder. The desktop notification carries the same warning while SpeakeX is inactive. **Retry local save** uses the completed transcript, and a successful retry clears the warning for that recording.

Settings can test an active global shortcut from another app. Rust consumes the activation while the test is waiting, and Settings reports success when the main window is out of focus. Leaving Shortcuts cancels the test.

On Wayland, **Enable global shortcut** opens the desktop’s shortcut setup. Settings displays the assigned combination and updates when the desktop remaps it or ends the session.

**Transcript outside SpeakeX** defaults to **Insert automatically**. **Clipboard only** copies the completed shortcut transcript for manual paste. On Wayland the control shows when keyboard access is required and offers **Allow keyboard access**. The full shortcut transcript is copied in both modes, independently of the **Auto-copy transcript** preference for Recorder.

## Tests

Feature tests live beside their controllers and presenters. `src/integration/page.integration.test.ts` exercises the workspace, including live session updates, local model setup, finalization, editing, History, and local retry. The Tauri WebView and CSP need a native smoke test in addition to the JavaScript suite.
