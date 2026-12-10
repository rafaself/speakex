# SpeakeX

SpeakeX is a local-first desktop transcription app built with Tauri v2, SvelteKit, TypeScript, and Rust.

The MVP transcribes speech on your device with Local Whisper. Recorder shows words as you speak, above the microphone button. You can also start recording from the tray or with a global shortcut, copy transcripts automatically, and save recordings in local History.

## MVP highlights

- Local-first desktop workflow with no separate backend service
- Manual recording controls in the app, tray, and through a global shortcut
- Live offline transcription with Local Whisper after model installation
- Local history, clipboard copy, and settings for retention behavior
- Privacy-aware hidden-window notifications for transcription outcomes

## Get started

On first launch, **First steps** guides you through installing Whisper, choosing a microphone, and recording a test. Choose **Set up later** to open Recorder and keep your progress. Reopen setup from **Settings → Preferences → Open First steps**.

Set up a global shortcut in **Settings → Shortcuts** and start a recording with the cursor in another app. **Transcript outside SpeakeX** defaults to **Insert automatically**. On GNOME Wayland, choose **Allow keyboard access** to let Local Whisper append stable words while you speak in supported GTK fields, including GNOME Text Editor. The complete transcript is copied when you stop. **Clipboard only** copies the result for Ctrl+V or ⌘V. On Windows, macOS, and X11, automatic delivery uses the final transcript when you stop.

SpeakeX defaults to **Whisper Base**. Choose **Install Whisper Base** in Recorder to download the model and enable recording. Tiny downloads faster and uses less memory. Change the model or language under **Settings → Transcription**. In Recorder, press the microphone button and speak. Stop to finalize the recording, then edit or copy the transcript in the same field.

Choose a **Recording limit** under **Settings → Audio input**. The default is 15 minutes. Changes apply to new recordings, and the file size limit can stop capture sooner.

## Repository docs

- `docs/architecture/project-structure.md` — repository map and directory responsibilities
- `docs/architecture/frontend.md` — frontend boundaries
- `docs/architecture/tauri-backend.md` — backend boundaries and data handling
- `docs/contributing/validation.md` — validation commands and environment notes
- `AGENTS.md` — short operational map for agents and contributors

## Development

Use Node 24 and npm. Run `npm ci` to install the locked frontend dependencies.

## Scripts

- `npm run dev` — start the frontend dev server
- `npm run tauri dev` — run the desktop app in development; on Linux hosts this automatically uses the `speakex-dev` Toolbox container
- `npm run test` — run the unit and integration test suite
- `npm run coverage` — run the test suite with coverage reporting
- `npm run check` — run the Svelte/TypeScript checks
- `npm run build` — build the frontend bundle
- `npm run tauri build` — build the desktop application; on Linux hosts this automatically uses the `speakex-dev` Toolbox container

## Cross-platform validation

GitHub Actions validates the desktop build surface on Linux, macOS, and Windows through `.github/workflows/cross-platform-validation.yml`.

Use `docs/contributing/validation.md` as the source of truth for local and CI validation commands. Keep README brief and operational.

## Linux packaging

SpeakeX is currently configured for a Linux-first AppImage packaging path. The operational details for Toolbox, packaging validation, and environment prerequisites live in `docs/contributing/validation.md`.

On Fedora, tray support depends on the desktop environment: KDE/Xfce-style trays work normally, while Fedora Workstation GNOME needs the AppIndicator/KStatusNotifierItem extension (`gnome-shell-extension-appindicator`) to show the SpeakeX tray icon.

## Privacy and license

Local Whisper uses the network to download model weights and processes recordings in the app. Local history and retained audio follow your preferences. [Backend guide](docs/architecture/tauri-backend.md)

SpeakeX is available under the [MIT license](LICENSE).
