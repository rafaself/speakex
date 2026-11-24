# Tauri Backend Architecture

SpeakEx uses a local Rust core for recording, transcription, persistence, tray behavior, and shortcuts. The WebView reaches the core through the Tauri commands in `src-tauri/src/commands/`. Secrets stay in the OS keychain, and Gemini requests originate in Rust.

## IPC and content security

Transcription, audio availability, and completed-recording discard accept a backend-issued session ID. The recorder authorizes the most recent completed session and resolves its file from private app storage. Paths returned to the UI are display metadata. The provider opens the resolved file once, validates the canonical path and PCM WAV header, and streams that handle. The unrestricted path-based Gemini command and WebView store and clipboard grants have been removed. Settings commands use the existing `settings.json` store and validate its allowed keys and values.

Production CSP permits bundled scripts, styles, images, and Tauri IPC. Tauri hashes the inline SvelteKit bootstrap. Vite development uses a separate local CSP that permits inline development styles and scripts and the loopback HMR socket. The main-window capability lists the window and event operations the UI uses. There is no WebView filesystem or browser-to-Gemini connection permission.

## Recording and local persistence

- `recorder.rs` owns the recording state machine and shared WAV capture. `recorder/linux.rs` discovers PulseAudio-compatible sources with `pactl` and opens the selected source for SpeakEx's own `parec` stream. CPAL remains the fallback on Linux and the capture backend on macOS and Windows.
- `recording_files.rs` owns recording validation, private storage, cleanup, and retention. New audio starts in `recordings/pending-v1` under app data. Captures have a 15-minute time cap and a 256 MiB file cap. The pending directory admits up to 64 recordings and reserves space for another maximum-size recording within a 512 MiB budget. Startup and new capture attempts sweep owned pending files older than 24 hours. Explicitly retained audio moves out of the pending directory. Existing recordings in the previous cache location remain available at their original paths.
- `manual_flow.rs` shares orchestration between manual and shortcut transcription. It saves the transcript before removing unretained audio when history is enabled. When history is disabled, successful transcription can proceed directly to the user's audio preference. The recording session ID doubles as the history ID. One in-flight operation owns a session. A local retry reuses the completed transcript and performs only unfinished local steps.
- SQLite owns history and error logs. Capture cancellation and completed-session discard remove pending audio. An interrupted Linux stream can leave a valid partial WAV in the pending directory. If the audio server moves the stream to a different input, SpeakEx discards the recording to protect the other input. Audio whose header was never finalized in a hard crash may need manual repair, and the UI authorizes only recordings completed in the current process. The expiry sweep runs while SpeakEx uses the pending directory.

## Provider and transport

`transcription.rs` defines the provider contract, transcript, and cleanup outcome. `gemini.rs` implements Gemini. `gemini/transport.rs` reuses a single HTTP client on a blocking worker, streams validated WAV files, limits response sizes, disables redirects and automatic POST retries, and applies deadlines to connection, upload, inference, and deletion. The current default model is `gemini-3.5-flash-lite`, Google's recommended replacement for 2.5 Flash.

Gemini cleanup is independent of transcript success. The transport records a generated remote file ID in SQLite before finalizing an upload. The journal stores IDs and retry timestamps without credentials, transcript text, or audio. Deletion uses bounded backoff with jitter and honors numeric `Retry-After` values within its retry budget. A numeric delay beyond the immediate retry budget is recorded for recovery. A delay the client cannot safely interpret defers to provider expiry. Startup and subsequent transcription can reclaim a small batch of due failures. Recovery uses the current OS-keychain credential, waits 15 minutes between attempts, and drops entries at the provider's 48-hour file expiration. If the app is offline or the previous Gemini project is inaccessible, deletion can remain unconfirmed until provider expiry. Upload and inference POSTs are never retried automatically after an ambiguous failure.

References. [Tauri CSP](https://v2.tauri.app/security/csp/), [Gemini model deprecation](https://aistudio.google.com/docs/deprecations), [Gemini Files retention](https://aistudio.google.com/docs/files#delete-uploaded).
