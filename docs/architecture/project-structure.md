# Project Structure

This document is the repository map for SpeakEx. It explains where code belongs today and which directories are the source of truth for architecture, UI, infrastructure, tests, and tooling.

## Top-Level Layout

```text
.
├─ README.md                     Product overview and quick start
├─ LICENSE                       MIT license
├─ package-lock.json             npm dependency lockfile
├─ AGENTS.md                     Repository-wide agent instructions
├─ docs/                         Architecture and contributor documentation
├─ scripts/                      Developer and build wrappers
├─ src/                          SvelteKit frontend
├─ src-tauri/                    Rust and Tauri desktop backend
├─ static/                       Static web assets
├─ build/                        Generated frontend build output
├─ .svelte-kit/                  Generated SvelteKit output
├─ node_modules/                 Installed frontend dependencies
└─ plan.md                       Historical implementation plan
```

## Frontend Layout

```text
src/
├─ routes/                       Route entrypoints
├─ integration/                  UI integration tests
└─ lib/
   ├─ components/               UI components and section views
   ├─ features/                 Feature logic, controllers, presenters, page helpers, tests
   ├─ native/                   Frontend adapters for Tauri/native commands
   ├─ settings/                 Settings schema and normalization
   └─ types/                    UI-facing shared types
```

- Keep route files focused on route composition.
- Put domain logic under `src/lib/features/`.
- Keep Tauri invoke wrappers behind `src/lib/native/` so the UI has a stable adapter boundary.

## Backend Layout

```text
src-tauri/
├─ src/                          Rust app bootstrap and backend modules
│  ├─ commands/                  Grouped Tauri command handlers by domain
│  ├─ recorder/                  Lifecycle, capture worker, WAV writer, and platform backends
│  ├─ recording_transcription/   Effects and tests for the shared recording transcription workflow
│  └─ transcription/providers/  Local Whisper, Gemini, and shared OpenAI/OpenRouter transport
├─ migrations/                   SQLite schema migrations
├─ capabilities/                 Tauri capability manifests
├─ icons/                        Desktop app icons
├─ tauri.conf.json               Tauri application configuration
└─ Cargo.toml                    Rust crate and dependency configuration
```

- `src/main.rs` is the desktop entrypoint.
- `src/lib.rs` wires the Tauri app and registered commands.
- Rust modules under `src/` own recording, transcription, tray behavior, shortcuts, notifications, secret storage, and persistence.

## Generated Artifacts

These directories are build outputs, not source-of-truth code:

- `build/`
- `.svelte-kit/`
- `node_modules/`
- `src-tauri/target/`

Do not treat generated output as implementation surface during refactors.

## Workspace composition

The Svelte route creates workspace-scoped models for Recorder and Settings. These models provide state and actions to the views and connect their feature controllers. Native adapters own WebView calls and subscriptions. The Rust entry point wires recorder, provider, storage, and desktop integrations. The recorder lifecycle, recording files, application workflow, and provider transport each own their respective state.
