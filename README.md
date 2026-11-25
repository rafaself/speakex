# SpeakEx

SpeakEx is a local-first desktop transcription app built with Tauri v2, SvelteKit, TypeScript, and Rust.

The current MVP lets you record audio from the main window, tray, or global shortcut, transcribe completed recordings with Gemini, OpenAI, or OpenRouter, automatically copy results to the clipboard, and keep a local transcription history on your machine.

## MVP highlights

- Local-first desktop workflow with no separate backend service
- Manual recording controls in the app, tray, and through a global shortcut
- Gemini, OpenAI, and OpenRouter transcription with separate OS-keychain credentials
- Local history, clipboard copy, and settings for retention behavior
- Privacy-aware hidden-window notifications for transcription outcomes

## Choose a transcription provider

In Settings, select Gemini, OpenAI, or OpenRouter and save the API key for that provider. OpenRouter also lets you choose a transcription model. OpenRouter receives the uploaded audio and routes it to the selected model. You can also select **Local recording only** and record without a key. Manual transcription actions name the upload destination. To send an existing recording to a different provider, select it in Settings, return to Recording, and use the separate transcription action while the audio is available.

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

SpeakEx is currently configured for a Linux-first AppImage packaging path. The operational details for Toolbox, packaging validation, and environment prerequisites live in `docs/contributing/validation.md`.

On Fedora, tray support depends on the desktop environment: KDE/Xfce-style trays work normally, while Fedora Workstation GNOME needs the AppIndicator/KStatusNotifierItem extension (`gnome-shell-extension-appindicator`) to show the SpeakEx tray icon.

## Privacy and license

SpeakEx sends recordings to the selected provider when transcription runs. Local history and retained audio follow the settings in SpeakEx. The backend guide describes pending recording and remote file cleanup policies. [Backend guide](docs/architecture/tauri-backend.md)

SpeakEx is available under the [MIT license](LICENSE).
