# Frontend Architecture

SpeakEx uses SvelteKit with a static SPA build for the Tauri WebView. Native commands, events, and window controls go through `src/lib/native/`.

## Boundaries

- `src/routes/` composes the workspace and connects stores to feature controllers.
- `src/lib/features/` owns recording, settings, history, and logs orchestration and presentation helpers.
- `src/lib/components/` renders the workspace and exposes actions through props.
- `src/lib/native/` owns Tauri invokes and event subscriptions.
- `src/lib/stores/` and `src/lib/settings/` own shared UI state and normalized settings.

Settings gets the provider catalog from Rust, and the selected provider controls which keychain entry the form can check, update, or remove. The recording controller sends session IDs with explicit actions for uploading, switching providers, or retrying local steps. Audio paths are display metadata. The recording pane shows provider cleanup and local persistence warnings alongside the transcript. Its local retry uses the existing recording ID so the backend can finish saving or cleaning up without another upload. Keyboard focus gives users access to the capture control. Activating the control starts recording.

## Tests

Feature tests live beside their controllers and presenters. `src/integration/page.integration.test.ts` exercises the composed workspace, including local-only recording, provider selection, explicit resubmission, warnings, and local retry. The Tauri WebView and CSP need a native smoke test in addition to the JavaScript suite.
