# Validation Guide

This document is the source of truth for repository validation commands and environment assumptions.

## Package Manager

Use npm and the Node version in `.nvmrc`. The CI matrix uses Node 24 and stable Rust.

- Local clean install with `npm ci`
- Use `npm install` when updating dependencies

Repository scripts, README examples, and the GitHub Actions workflow are aligned to `npm`.

## Frontend Validation

- Full test suite: `npm run test`
- Focused tests: `npm run test -- src/lib/features/history/controller.test.ts src/lib/features/logs/controller.test.ts src/lib/features/recording/controller.test.ts src/lib/features/settings/controller.test.ts src/integration/page.integration.test.ts`
- Type and Svelte checks: `npm run check`
- Frontend bundle build: `npm run build`

For structural frontend changes, prefer this order:

1. Focused tests for the touched feature slice.
2. `npm run check`.
3. `npm run build` when routes, components, or build-facing imports changed.

## Rust And Tauri Validation

Install CMake and a native C++ compiler for the bundled Whisper CPU engine. Use `gcc-c++` and `cmake` in the Fedora Toolbox, `build-essential` and `cmake` on Debian-based Linux, Xcode command line tools and CMake on macOS, and MSVC Build Tools and CMake on Windows.

On Linux and macOS, the Tauri wrapper and CI use the bindings bundled with whisper-rs-sys. Set `WHISPER_DONT_GENERATE_BINDINGS=1` before invoking Cargo directly on those platforms to use the same bindings. Windows builds generate bindings for the Windows C ABI. Set `LIBCLANG_PATH` to the `bin` directory of an LLVM installation containing `libclang.dll`.

The AVX2 backend on Linux x86-64 requires CMake 3.19 or newer and GNU binutils. When reusing a Cargo target directory after changes to `.cargo/config.toml` or `src-tauri/native/`, run `cargo clean --manifest-path src-tauri/Cargo.toml -p whisper-rs-sys` before rebuilding. The dependency build script does not track those inputs.

- Format check: `cargo fmt --manifest-path src-tauri/Cargo.toml --all --check`
- Type and dependency check: `cargo check --locked --manifest-path src-tauri/Cargo.toml`
- Rust tests: `cargo test --locked --manifest-path src-tauri/Cargo.toml`
- Lint: `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`

For broader desktop validation, also run:

- `npm run tauri build -- --debug --no-bundle`

To smoke-test single-instance startup, launch SpeakeX twice with the same app data directory. Confirm that the second launch exits and the existing window and tray remain in use. Close the main window so it hides to the tray, then launch SpeakeX again and confirm the same window returns. Quit from the tray and check that a fresh launch opens normally.

## Linux Notes

- On Linux hosts, `npm run tauri dev` and `npm run tauri build` go through `scripts/run-tauri.mjs`.
- The wrapper uses the `speakex-dev` Toolbox container by default. With the native dependencies available locally, set `SPEAKEX_SKIP_TOOLBOX=1`. Linux CI sets this after installing the desktop libraries.
- The build wrapper sets `NO_STRIP=1` for Linux packaging builds to avoid the known AppImage strip failure on `.relr.dyn` libraries.
- On Fedora, the tray runtime dependency is `libayatana-appindicator-gtk3`.
- On Fedora Workstation with GNOME, the tray icon is not shown by default; users need the AppIndicator/KStatusNotifierItem shell extension (`gnome-shell-extension-appindicator`) for the SpeakeX tray to appear.

## Linux runtime smoke test

Install `pactl` and `parec` for direct per-stream device selection on PulseAudio or PipeWire's PulseAudio server. Linux falls back to CPAL when the PulseAudio tools or server are unavailable.

For the opt-in audio test, use a private PulseAudio-compatible server with two synthetic sources named `speakex_test_default` and `speakex_test_selected`. Set the first as that server's default and set `PULSE_SERVER` to its private socket. Run the following command.

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml captures_selected_linux_source_without_changing_default -- --ignored
```

If the selected source came from a removable module on the private server, set `SPEAKEX_TEST_SELECTED_MODULE` to that module ID to exercise disconnection. Set `SPEAKEX_TEST_EXPECT_REROUTE=1` when the private server moves the stream to its default source. SpeakeX then discards the affected recording. The other case verifies partial WAV preservation.

For the desktop fallback check, configure a ready transcription provider and select `speakex_test_selected` in Settings. Remove the selected input while the recorder is idle. Confirm the picker excludes it and start a recording from the window, tray, and shortcut in turn. Each recording should use `speakex_test_default`. Remove the remaining input to check the disabled recording controls, then reconnect the saved source and verify that SpeakeX records from it again.

For CSP, launch the binary from the no-bundle Tauri build in a clean profile. Check the rendered recording and settings views, native settings and recording IPC, and that the WebView blocks inline script injection. This runtime smoke check is separate from the cross-platform compile and test job.

For First steps, open a fresh profile. At the default and minimum window sizes, check the stable footer, keyboard focus after Back and Continue, and both themes. Toggle reduced motion and confirm the controls and progress remain usable. Select a model and verify that it persists, then install Whisper or use an existing model. Select a microphone, record audio, and verify the meter, timer, and transcript. Exercise the optional shortcut capture, cancel, activate, and skip paths. Defer setup, relaunch, and reopen it from Preferences to check resume behavior.

For Recorder, verify that the transcript field remains above the microphone control at the default and minimum sizes. Install the local model and feed continuous audio through an isolated input. Verify that words appear before Stop and remain visible during finalization, the timer advances, and the level meter responds to speech. Stop and edit the result in the same field. Verify that Copy text writes the edited text to the system clipboard. Record again and discard to check that the cancelled transcript clears. Check that Diagnostics is reachable from Settings.

In **Settings → Audio input**, change **Recording limit** from 15 to 30 minutes, reopen the app, and verify that Recorder displays **30:00 max** on a new capture. Change the preference to 5 minutes during that capture. Verify that the current capture still shows 30 minutes and the next capture shows 5 minutes. After either the time or WAV size limit stops capture, verify that Recorder offers transcription of the completed audio.

For Wayland shortcuts on GNOME, start SpeakeX in the desktop session and select **Enable global shortcut** in Settings. Assign a shortcut in the desktop prompt. Check **Test shortcut** from another native Wayland app, then use the assigned key a second time outside SpeakeX to start recording. Verify the recording notification arrives without changing focus. Stop the recording, relaunch SpeakeX, then test the restored shortcut. Clear the shortcut in Settings and check that activation stops. Repeat with an unavailable portal or a cancelled prompt and verify the recorder remains available.

For Wayland external dictation, configure a ready Local Whisper model and an active global shortcut. With **Auto-copy transcript** off, open Settings → Shortcuts and select **Insert automatically**. Dismiss the **Allow keyboard access** prompt and dictate in a GTK editor. The field should remain unchanged and the final transcript should be available to paste. Approve keyboard access, place the caret in a note in GNOME Text Editor, and press the shortcut. Use an explicit language hint for the latency check and speak continuously for at least ten seconds. Check that confirmed words appear before the first five-second segment ends, with multiple additions before Stop. Repeat with two phrases separated by a short pause. Each addition should appear once at the caret. Check that the final transcript is on the clipboard. Repeat after moving the caret or changing fields during speech and while focused on a password field. Automatic writes should stop when SpeakeX detects the change. Switch to **Clipboard only** and repeat a recording. The field should remain unchanged until Ctrl+V. After restarting SpeakeX, **Allow keyboard access** can restore a previously saved grant if the desktop remembers it.

For Local Whisper's speech check, replay instrumental music into a test microphone and verify that GNOME Text Editor stays empty. Repeat with speech over music, including the spoken word “music.” Verify that the note receives words during playback and that the final clipboard text preserves spoken words and omits music captions. Repeat with **Clipboard only** and with keyboard access dismissed to verify manual paste.

In Firefox, focus a text input and start shortcut dictation with a virtual microphone playing continuous speech. End the keyboard-control session from the desktop while the audio is still playing. Verify that the field stops receiving text, capture continues, and stopping produces a clipboard transcript with the **Restore keyboard access** message. Start another shortcut recording and verify a single restore attempt. If the portal prompts, approve it, finish that recording, and refocus the field before starting again. Dismiss a fresh restore attempt and verify later recordings use the clipboard until you retry from **Settings → Shortcuts**. With keyboard access ready, use a field without the editable accessibility interface and verify the **Paste with Ctrl+V** notification.

For shortcut history, enable **Save history**, leave History open, then start and stop a shortcut recording from another app. The saved entry should appear without leaving History. Repeat while switching **Save history** off before stopping. The clipboard should receive the result and the History count should stay the same. In an isolated test profile, simulate a failed History insert. The clipboard should still receive the result, and both the desktop notification and the workspace should explain the failure. Restore database writes and use **Retry local save** in Recorder. The entry should appear once and the warning should clear.

## Offline Whisper benchmark

Install a model from Settings in a clean profile. Relaunch the built app with external networking isolated and transcribe a recording using the installed model. Confirm that history, clipboard, and retention match the saved preferences, and exercise the hidden-window shortcut with paste enabled. Select a model that has not been installed and verify that the window, tray, and shortcut prevent a new capture. Change model readiness during an existing capture and verify that the capture can still be stopped. See the model comparison and CPU test conditions. [Model benchmark](offline-whisper-benchmark.md)

On a Linux x86-64 machine with AVX2, measure from **Stop and transcribe** to the appearance of the transcript. Repeat with the same audio and language using `SPEAKEX_WHISPER_PORTABLE=1` when launching the same binary. Relaunch before comparing a cold run and take a second recording in each process to compare warm runs.

## Dependency audits

Use `npm audit` for the entire frontend lockfile and `npm audit --omit=dev` for npm production dependencies. Use `cargo audit --file src-tauri/Cargo.lock` for Rust. Review the dependency path and affected application surface when auditing. The desktop WebView ships static assets. It has no SvelteKit server, server-side cookies, form actions, or remote functions.

## Environment Limitations

Rust validation can fail in this environment when desktop system libraries required by Tauri are missing, especially WebKitGTK, GTK, or ALSA dependencies. If that happens:

1. Record the exact command that failed.
2. Record the missing system dependency reported by the toolchain.
3. Do not change unrelated code to work around the host environment.

## CI Surface

The matrix runs npm unit and integration tests, frontend type-checks and builds, Rust checks and tests, and Tauri no-bundle builds on Linux, macOS, and Windows. The Linux job also checks Rust formatting and Clippy. Provider tests use doubles and in-memory request and response fixtures and run without provider credentials. A successful build establishes build compatibility. Native audio, keychain, clipboard, notifications, and shortcuts need platform runtime checks.
