# SpeakeX

SpeakeX is a local-first desktop transcription app built with Tauri v2, SvelteKit, TypeScript, and Rust.

The current MVP lets you record audio from the main window, tray, or global shortcut, transcribe completed recordings on-device with Local Whisper or online with Gemini, OpenAI, or OpenRouter, automatically copy results to the clipboard, and keep a local transcription history on your machine.

## MVP highlights

- Local-first desktop workflow with no separate backend service
- Manual recording controls in the app, tray, and through a global shortcut
- Offline CPU transcription with Local Whisper after model installation
- Gemini, OpenAI, and OpenRouter transcription with separate OS-keychain credentials
- Local history, clipboard copy, and settings for retention behavior
- Privacy-aware hidden-window notifications for transcription outcomes

## Choose a transcription provider

On first launch, **First steps** opens in its own view. Install Whisper or connect a cloud provider, choose a microphone, and record a test to see your transcript in the same view. Choose **Set up later** to open Recorder and keep your progress. Reopen the setup from **Settings → Preferences → Open First steps**.

Set up a global shortcut in **Settings → Shortcuts** and start a recording with the cursor in another app. **Transcript outside SpeakeX** defaults to **Insert automatically**. On GNOME Wayland, choose **Allow keyboard access** to let Local Whisper append stable words while you speak in supported GTK fields, including GNOME Text Editor. The complete transcript is copied when you stop. **Clipboard only** copies the result for Ctrl+V or ⌘V. On Windows, macOS, and X11, automatic delivery uses the final transcript when you stop.

SpeakeX defaults to **Local Whisper** with **Whisper Base**. Choose **Install Whisper Base** in Recorder to download the model and enable recording. Tiny downloads faster and uses less memory. After installation, transcription works offline and keeps audio on your device. You can change the model and language in **Settings → Transcription**. SpeakeX remembers the Whisper and cloud language choices separately.

For cloud transcription, select Gemini, OpenAI, or OpenRouter in **Settings → Transcription**. Save the API key there, or open the Recorder and choose **Configure OpenAI**, **Configure Gemini**, or **Configure OpenRouter**. SpeakeX stores the key in the system keychain. OpenRouter receives the uploaded audio and routes it to the model chosen in Settings. Select **Local recording only** to capture audio from the tray or global shortcut. To send an existing recording to a different provider, select it in Settings, return to Recorder, and use the separate transcription action while the audio is available.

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

Cloud transcription sends the recording to the selected provider. Local Whisper uses the network to download model weights and processes recordings in the app. Local history and retained audio follow the settings in SpeakeX. The backend guide describes pending recording and remote file cleanup policies. [Backend guide](docs/architecture/tauri-backend.md)

SpeakeX is available under the [MIT license](LICENSE).
