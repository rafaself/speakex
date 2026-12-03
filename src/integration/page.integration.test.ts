import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import "@testing-library/jest-dom/vitest";

import { createDefaultAppSettings, normalizeStoredAppSettings, toStoredAppSettings } from "$lib/settings/schema";
import type { RecordingUpdate } from "$lib/native/recording";
import Page from "../routes/+page.svelte";

const historyMocks = vi.hoisted(() => ({
  clearHistory: vi.fn(),
  deleteTranscription: vi.fn(),
  getHistory: vi.fn(),
  getTranscription: vi.fn()
}));
const recordingMocks = vi.hoisted(() => ({
  cancelRecording: vi.fn(),
  getCompletedRecording: vi.fn(),
  getRecordingStatus: vi.fn(),
  listenForRecordingUpdates: vi.fn(),
  setRecordingMeterEnabled: vi.fn(),
  listRecordingInputDevices: vi.fn(),
  startRecording: vi.fn(),
  stopRecording: vi.fn()
}));
const transcriptionMocks = vi.hoisted(() => ({
  copyTranscript: vi.fn(),
  getCompletedTranscriptionStatus: vi.fn(),
  runCompletedRecordingTranscription: vi.fn()
}));
const shortcutMocks = vi.hoisted(() => ({
  applyRecordingShortcut: vi.fn(),
  getRecordingShortcutStatus: vi.fn(),
  listenForRecordingShortcutChanges: vi.fn().mockResolvedValue(() => undefined),
  testRecordingShortcut: vi.fn(),
  cancelRecordingShortcutTest: vi.fn()
}));
const settingsMocks = vi.hoisted(() => ({
  getAutoPastePermission: vi.fn(),
  getTranscriptionProviderReadiness: vi.fn(),
  installWhisperModel: vi.fn(),
  loadAppSettings: vi.fn(),
  listTranscriptionProviders: vi.fn(),
  listenForAutoPastePermission: vi.fn(),
  requestAutoPastePermission: vi.fn(),
  saveAppSettings: vi.fn()
}));
const secretStoreMocks = vi.hoisted(() => ({
  clearProviderApiKey: vi.fn(),
  saveProviderApiKey: vi.fn()
}));
const logsMocks = vi.hoisted(() => ({
  clearErrorLogs: vi.fn(),
  createErrorLog: vi.fn(),
  getErrorLogs: vi.fn()
}));

vi.mock("$lib/native/history", () => ({
  clearHistory: historyMocks.clearHistory,
  deleteTranscription: historyMocks.deleteTranscription,
  getHistory: historyMocks.getHistory,
  getTranscription: historyMocks.getTranscription
}));

vi.mock("$lib/native/recording", () => ({
  cancelRecording: recordingMocks.cancelRecording,
  getCompletedRecording: recordingMocks.getCompletedRecording,
  getRecordingStatus: recordingMocks.getRecordingStatus,
  listenForRecordingUpdates: recordingMocks.listenForRecordingUpdates,
  setRecordingMeterEnabled: recordingMocks.setRecordingMeterEnabled,
  listRecordingInputDevices: recordingMocks.listRecordingInputDevices,
  startRecording: recordingMocks.startRecording,
  stopRecording: recordingMocks.stopRecording
}));

vi.mock("$lib/native/transcription", () => ({
  copyTranscript: transcriptionMocks.copyTranscript,
  getCompletedTranscriptionStatus: transcriptionMocks.getCompletedTranscriptionStatus,
  runCompletedRecordingTranscription: transcriptionMocks.runCompletedRecordingTranscription
}));

vi.mock("$lib/native/logs", () => logsMocks);

vi.mock("$lib/native/shortcut", () => shortcutMocks);

vi.mock("$lib/native/settings", () => ({
  getAutoPastePermission: settingsMocks.getAutoPastePermission,
  getTranscriptionProviderReadiness: settingsMocks.getTranscriptionProviderReadiness,
  installWhisperModel: settingsMocks.installWhisperModel,
  loadAppSettings: settingsMocks.loadAppSettings,
  listTranscriptionProviders: settingsMocks.listTranscriptionProviders,
  listenForAutoPastePermission: settingsMocks.listenForAutoPastePermission,
  requestAutoPastePermission: settingsMocks.requestAutoPastePermission,
  saveAppSettings: settingsMocks.saveAppSettings
}));

vi.mock("$lib/native/secret-store", () => ({
  clearProviderApiKey: secretStoreMocks.clearProviderApiKey,
  saveProviderApiKey: secretStoreMocks.saveProviderApiKey
}));

function createHistorySummary(id: string, text: string) {
  return {
    id,
    text,
    provider: "Gemini",
    model: "1.5-pro",
    language: "en-US",
    durationMs: 42_000,
    copiedToClipboard: true,
    hasAudioFile: true,
    hasError: false,
    createdAt: "2026-04-28T12:00:00.000Z"
  };
}

function createHistoryEntry(id: string, text: string) {
  return {
    id,
    text,
    provider: "Gemini",
    model: "1.5-pro",
    language: "en-US",
    durationMs: 42_000,
    audioPath: `/tmp/${id}.wav`,
    audioDeleted: false,
    copiedToClipboard: true,
    error: null,
    createdAt: "2026-04-28T12:00:00.000Z"
  };
}

function createStoppedRecording(sessionId: string) {
  return {
    sessionId,
    audioInput: {
      path: `/tmp/${sessionId}.wav`,
      mimeType: "audio/wav",
      durationMs: 42_000
    },
    inputDeviceName: "USB Mic",
    sampleRateHz: 48_000,
    channels: 2,
    fileSizeBytes: 256_000,
    limitReached: false
  };
}

const workspaceNavigation = () => within(screen.getByRole("navigation", { name: "Workspace" }));
const settingsNavigation = () => within(screen.getByRole("navigation", { name: "Settings sections" }));

describe("+page integration", () => {
  let publishRecordingUpdate: (update: RecordingUpdate) => void;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.removeItem("speakex.theme");
    localStorage.setItem("speakex.first-steps", JSON.stringify({ dismissed: true, hasTranscript: false }));

    settingsMocks.loadAppSettings.mockResolvedValue(createDefaultAppSettings());
    settingsMocks.getAutoPastePermission.mockResolvedValue("native");
    settingsMocks.installWhisperModel.mockResolvedValue(undefined);
    settingsMocks.listenForAutoPastePermission.mockResolvedValue(() => undefined);
    settingsMocks.requestAutoPastePermission.mockResolvedValue(undefined);
    settingsMocks.listTranscriptionProviders.mockResolvedValue([
      { id: "gemini", label: "Gemini", defaultModel: "gemini-3.5-flash-lite", setup: "apiKey", models: [] },
      { id: "openai", label: "OpenAI", defaultModel: "gpt-transcribe", setup: "apiKey", models: [] },
      {
        id: "openrouter",
        label: "OpenRouter",
        defaultModel: "openai/gpt-transcribe",
        setup: "apiKey",
        models: [
          { id: "openai/gpt-transcribe", label: "GPT Transcribe" },
          { id: "google/gemini-3.5-transcribe", label: "Gemini 3.5 Transcribe" }
        ]
      },
      {
        id: "local-whisper",
        label: "Local Whisper",
        setup: "localModel",
        defaultModel: "base-q5_1",
        languageHints: [
          { code: "es", name: "spanish" },
          { code: "ja", name: "japanese" },
          { code: "en", name: "english" }
        ],
        models: [
          { id: "tiny-q5_1", label: "Whisper Tiny", downloadSizeBytes: 32_152_673 },
          { id: "base-q5_1", label: "Whisper Base", downloadSizeBytes: 59_707_625 }
        ]
      }
    ]);
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);
    secretStoreMocks.clearProviderApiKey.mockResolvedValue(true);
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async (provider) =>
      provider === "local-whisper" ? "missingLocalModel" : "missingApiKey"
    );
    secretStoreMocks.saveProviderApiKey.mockResolvedValue(undefined);
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      state: "unconfigured",
      source: "none",
      requestedShortcut: null,
      activeShortcut: null,
      detail: null
    });
    shortcutMocks.applyRecordingShortcut.mockImplementation(async (shortcut: string | null) =>
      shortcut === null
        ? {
            state: "unconfigured",
            source: "none",
            requestedShortcut: null,
            activeShortcut: null,
            detail: null
          }
        : {
            state: "active",
            source: "saved",
            requestedShortcut: shortcut,
            activeShortcut: shortcut,
            detail: null
          }
    );
    recordingMocks.listenForRecordingUpdates.mockImplementation(async (listener) => {
      publishRecordingUpdate = listener;
      return () => undefined;
    });
    recordingMocks.setRecordingMeterEnabled.mockResolvedValue(undefined);
    recordingMocks.getCompletedRecording.mockImplementation(async (id: string) => createStoppedRecording(id));
    recordingMocks.listRecordingInputDevices.mockResolvedValue([
      { name: "USB Mic", label: "USB Mic", isDefault: true }
    ]);
    recordingMocks.startRecording.mockResolvedValue({
      id: "session-1",
      inputDeviceName: "USB Mic"
    });
    recordingMocks.stopRecording.mockResolvedValue(createStoppedRecording("session-1"));
    recordingMocks.cancelRecording.mockResolvedValue({
      sessionId: "session-1",
      deletedAudioPath: "/tmp/session-1.wav"
    });
    recordingMocks.getRecordingStatus.mockResolvedValue({
      phase: "idle",
      activeSessionId: null,
      inputDeviceName: null,
      elapsedMs: null,
      inputPeak: null,
      remainingMs: null,
      maxDurationMs: 900_000,
      limitReached: false,
      lastCompletedSessionId: null
    });
    historyMocks.getHistory.mockResolvedValue([
      createHistorySummary("entry-1", "First transcript line"),
      createHistorySummary("entry-2", "Second transcript line")
    ]);
    historyMocks.getTranscription.mockImplementation(async (id: string) =>
      id === "entry-1"
        ? createHistoryEntry("entry-1", "First transcript line\nFull transcript body")
        : createHistoryEntry("entry-2", "Second transcript line\nAnother transcript body")
    );
    historyMocks.clearHistory.mockResolvedValue({ deletedCount: 2 });
    historyMocks.deleteTranscription.mockResolvedValue({ deleted: true });
    logsMocks.clearErrorLogs.mockResolvedValue({ deletedCount: 1 });
    logsMocks.createErrorLog.mockResolvedValue(undefined);
    logsMocks.getErrorLogs.mockResolvedValue([]);
    transcriptionMocks.copyTranscript.mockResolvedValue(undefined);
    transcriptionMocks.getCompletedTranscriptionStatus.mockResolvedValue({
      attemptedProvider: null, hasAudio: true, hasResult: false, canRetryLocalSteps: false
    });
    transcriptionMocks.runCompletedRecordingTranscription.mockResolvedValue({
      transcript: {
        text: "Transcript ready",
        provider: "Gemini",
        model: "1.5-pro",
        language: "en-US",
        durationMs: 42_000
      },
      remoteCleanupError: null,
      historyId: "entry-3",
      historySaved: true,
      historyError: null,
      copiedToClipboard: true,
      clipboardError: null,
      audioDeleted: false,
      audioDeleteError: null,
      retainedAudioPath: "/tmp/entry-3.wav"
    });
  });

  it("uses the normal Recorder to capture the first transcript after installing Whisper", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    let installed = false;
    let finishInstall = () => {};
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async () =>
      installed ? "ready" : "missingLocalModel"
    );
    settingsMocks.installWhisperModel.mockImplementation(async (_model, onProgress) => {
      onProgress({ downloadedBytes: 25, totalBytes: 100 });
      await new Promise<void>((resolve) => { finishInstall = resolve; });
      installed = true;
    });
    const firstLaunch = render(Page);
    expect(await screen.findByRole("heading", { name: "First steps" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Record a test" })).toBeNull();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Install Whisper Base" }));
    expect(await screen.findByRole("progressbar", { name: "Whisper model download" })).toHaveValue(25);
    expect(screen.queryByRole("button", { name: "Record a test" })).toBeNull();
    finishInstall();

    await user.click(await screen.findByRole("button", { name: "Record a test" }));
    const stop = await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" });
    await waitFor(() => expect(stop).toHaveFocus());
    expect(screen.queryByRole("heading", { name: "First steps" })).toBeNull();
    await user.click(stop);

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");
    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledWith(
      "session-1", { kind: "transcribe", expectedProvider: "local-whisper" }
    );
    await user.click(screen.getByRole("button", { name: "Continue first steps" }));
    expect(screen.getByRole("heading", { name: "First steps" })).toHaveFocus();
    expect(screen.getByText("First transcript complete.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");

    firstLaunch.unmount();
    render(Page);
    expect(screen.queryByRole("heading", { name: "First steps" })).toBeNull();
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    await user.click(screen.getByRole("button", { name: "Open First steps" }));
    expect(await screen.findByText("First transcript complete.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Record a test" })).toBeNull();
  });

  it("opens cloud setup from First steps and lets the user defer the checklist", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    render(Page);
    await user.click(await screen.findByRole("button", { name: "Use a cloud provider" }));
    const provider = screen.getByLabelText("Provider");
    expect(provider).toHaveFocus();
    await user.selectOptions(provider, "openai");
    expect(await screen.findByLabelText("OpenAI API key")).toBeVisible();
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    expect(await screen.findByRole("heading", { name: "First steps" })).toBeVisible();
    expect(await screen.findByRole("button", { name: "Configure OpenAI" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Set up later" }));
    expect(screen.queryByRole("heading", { name: "First steps" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Start recording" })).toBeNull();
    expect(screen.getByRole("button", { name: "Configure OpenAI" })).toHaveFocus();
  });

  it("guides optional shortcut setup and only requests paste access on demand", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    settingsMocks.getAutoPastePermission.mockResolvedValue("needsPermission");
    shortcutMocks.testRecordingShortcut.mockResolvedValue(undefined);
    render(Page);
    await user.click(await screen.findByRole("button", { name: "Set up shortcut" }));
    expect(screen.getByRole("heading", { name: "Shortcuts" })).toBeVisible();
    const shortcut = screen.getByRole("button", { name: "Recording shortcut" });
    expect(shortcut).toHaveFocus();
    await fireEvent.keyDown(shortcut, { key: "k", code: "KeyK", ctrlKey: true, altKey: true });
    await user.click(screen.getByRole("button", { name: "Save and activate" }));
    await waitFor(() => expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalled());
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Test shortcut" }));
    shortcutMocks.testRecordingShortcut.mock.calls[0][0]("received");
    expect(await screen.findByText("Shortcut received from another app.")).toBeVisible();
    expect(settingsMocks.requestAutoPastePermission).not.toHaveBeenCalled();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalledWith(
      expect.objectContaining({ pasteAfterShortcutRecording: true })
    );

    await user.click(screen.getByRole("button", { name: "Enable auto-paste" }));
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ pasteAfterShortcutRecording: true })
    ));
    expect(await screen.findByText(/copied to the clipboard until you allow keyboard access/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Allow keyboard access" }));
    expect(settingsMocks.requestAutoPastePermission).toHaveBeenCalledOnce();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
  });

  it("renders the SpeakeX shell and navigates from recording to settings", async () => {
    const user = userEvent.setup();

    render(Page);

    await screen.findByRole("heading", { name: "Recorder" });

    expect(screen.getByText("SpeakeX")).toBeTruthy();
    expect(document.title).toBe("SpeakeX — Local-first Transcription");
    expect(screen.queryByText("Ready to capture a local recording.")).toBeNull();
    expect(screen.queryByText("Status:")).toBeNull();
    expect(screen.queryByText("No recorded audio yet.")).toBeNull();
    expect(screen.queryByDisplayValue("pong from Rust")).toBeNull();
    expect(await screen.findByRole("button", { name: "Install Whisper Base" })).toBeEnabled();
    expect(screen.getByRole("heading", { name: "Set up transcription" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "New chat" })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();

    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));

    expect(await screen.findByRole("heading", { name: "Settings" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Transcription" })).toBeVisible();
    expect(screen.getByText(/Preferences are stored locally/i)).toBeTruthy();
    expect(await screen.findByText("Auto-detect (English (US))")).toBeTruthy();
  });

  it("remembers the Settings section and opens Transcription from the Recorder setup link", async () => {
    const user = userEvent.setup();
    render(Page);

    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    expect(settingsNavigation().getByRole("button", { name: "Preferences" })).toHaveAttribute("aria-current", "page");

    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Change provider" }));
    expect(screen.getByRole("heading", { name: "Transcription" })).toBeVisible();
    expect(settingsNavigation().getByRole("button", { name: "Transcription" })).toHaveAttribute("aria-current", "page");
  });

  it("fills only the selected icon in each sidebar when navigation changes", async () => {
    const user = userEvent.setup();
    render(Page);

    const expectFilledSelection = (navigation: ReturnType<typeof within>, selected: string) => {
      const current = navigation.getByRole("button", { name: selected });
      expect(current).toHaveAttribute("aria-current", "page");

      for (const button of navigation.getAllByRole("button")) {
        const icon = button.querySelector("svg");
        expect(icon).toHaveAttribute("aria-hidden", "true");
        expect(icon).toHaveAttribute("fill", button === current ? "currentColor" : "none");
      }
    };

    expectFilledSelection(workspaceNavigation(), "Recorder");
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expectFilledSelection(workspaceNavigation(), "History");
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    expectFilledSelection(workspaceNavigation(), "Settings");
    expectFilledSelection(settingsNavigation(), "Transcription");
    await user.click(settingsNavigation().getByRole("button", { name: "Appearance" }));
    expectFilledSelection(settingsNavigation(), "Appearance");
  });

  it("opens and focuses a setting from a keyboard search without changing its value", async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));

    const search = screen.getByRole("searchbox", { name: "Search settings" });
    await user.type(search, "clipboard");
    const result = screen.getByRole("button", { name: "Auto-copy transcript Preferences" });
    expect(settingsNavigation().getByRole("button", { name: "Transcription" })).toBeVisible();
    await user.tab();
    expect(result).toHaveFocus();
    await user.keyboard("{Enter}");

    expect(screen.getByRole("heading", { name: "Preferences" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Toggle auto-copy transcript" })).toHaveFocus();
    expect(search).toHaveValue("");
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
  });

  it("changes the theme across the workspace and restores it when the page reopens", async () => {
    const user = userEvent.setup();
    const theme = () => screen.getByRole("combobox", { name: "Theme" });
    const page = render(Page);

    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "theme{Enter}");
    expect(theme()).toHaveFocus();

    await user.selectOptions(theme(), "light");
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(document.documentElement).toHaveAttribute("data-theme", "light");

    page.unmount();
    render(Page);
    expect(document.documentElement).toHaveAttribute("data-theme", "light");
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Appearance" }));
    expect(theme()).toHaveValue("light");

    await user.selectOptions(theme(), "dark");
    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
  });

  it("keeps browsing available for an empty search result and uses the section heading for an unavailable control", async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Audio input" }));

    const search = screen.getByRole("searchbox", { name: "Search settings" });
    await user.type(search, "nothing matches this{Enter}");
    expect(screen.getByText("No matching settings.")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Audio input" })).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.queryByText("No matching settings.")).not.toBeInTheDocument();

    await user.type(search, "api key{Enter}");
    expect(screen.getByRole("heading", { name: "Transcription" })).toHaveFocus();
    expect(screen.getByLabelText("Provider")).toHaveValue("local-whisper");
    expect(secretStoreMocks.saveProviderApiKey).not.toHaveBeenCalled();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
  });

  it("shows diagnostics under Settings and keeps the log actions available", async () => {
    const user = userEvent.setup();
    logsMocks.getErrorLogs.mockResolvedValue([{
      id: "log-1", scope: "recording", source: "app",
      summary: "Microphone unavailable", detail: "The device disconnected.", createdAt: "2026-04-28T12:00:00Z"
    }]);
    render(Page);
    const navigation = workspaceNavigation();
    expect(navigation.getAllByRole("button")).toHaveLength(3);
    expect(navigation.getByRole("button", { name: "Recorder" })).toBeVisible();
    expect(navigation.getByRole("button", { name: "History" })).toBeVisible();
    await user.click(navigation.getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Diagnostics" }));

    expect(await screen.findByRole("heading", { name: "Diagnostics" })).toBeVisible();
    expect(await screen.findByText("The device disconnected.")).toBeVisible();
    expect(navigation.getByRole("button", { name: "Settings" })).toHaveAttribute("aria-current", "page");
    await user.click(screen.getByRole("button", { name: "Clear all" }));
    expect(await screen.findByText("No persisted errors yet.")).toBeVisible();
    expect(logsMocks.clearErrorLogs).toHaveBeenCalledTimes(1);
    await user.click(settingsNavigation().getByRole("button", { name: "Transcription" }));
    expect(screen.getByRole("heading", { name: "Transcription" })).toBeVisible();
  });

  it("guides a shortcut test from another app and reports receipt separately from recording", async () => {
    const user = userEvent.setup();
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      state: "active", source: "saved", requestedShortcut: "Ctrl+Alt+S", activeShortcut: "Ctrl+Alt+S", detail: null
    });
    shortcutMocks.testRecordingShortcut.mockResolvedValue(undefined);
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    await user.click(await screen.findByRole("button", { name: "Test shortcut" }));

    expect(await screen.findByText(/Switch to another app/)).toBeVisible();
    const reportOutcome = shortcutMocks.testRecordingShortcut.mock.calls[0][0];
    reportOutcome("received");
    expect(await screen.findByText("Shortcut received from another app.")).toBeVisible();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
  });

  it("opens Wayland shortcut setup and displays the trigger assigned by the desktop", async () => {
    const user = userEvent.setup();
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      backend: "waylandPortal", state: "setupRequired", source: "default",
      requestedShortcut: "Ctrl+Alt+A", activeShortcut: null, detail: null
    });
    shortcutMocks.applyRecordingShortcut.mockResolvedValue({
      backend: "waylandPortal", state: "active", source: "custom",
      requestedShortcut: "Ctrl+Alt+A", activeShortcut: "Ctrl+Shift+R", detail: null
    });
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    expect(await screen.findByText(/Setup required/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Test shortcut" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Enable global shortcut" }));
    expect(await screen.findByText("Global shortcut active · Ctrl+Shift+R")).toBeVisible();
    expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith("Ctrl+Alt+A");
    expect(screen.getByRole("button", { name: "Test shortcut" })).toBeEnabled();

    const reportStatus = shortcutMocks.listenForRecordingShortcutChanges.mock.calls[0][0];
    reportStatus({
      backend: "waylandPortal", state: "unavailable", source: "custom",
      requestedShortcut: "Ctrl+Alt+A", activeShortcut: null, detail: "The desktop shortcut session ended."
    });
    expect(await screen.findByText("The desktop shortcut session ended.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Test shortcut" })).toBeNull();
  });

  it("shows the clipboard fallback and lets the user reconnect Wayland auto-paste", async () => {
    const user = userEvent.setup();
    settingsMocks.getAutoPastePermission.mockResolvedValue("needsPermission");
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    expect(await screen.findByText(/desktop will ask for keyboard permission/)).toBeVisible();

    const toggle = screen.getByRole("button", { name: "Toggle auto-paste outside SpeakeX" });
    await user.click(toggle);
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith(
      expect.objectContaining({ pasteAfterShortcutRecording: true })
    ));
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    expect(await screen.findByText(/copied to the clipboard until you allow keyboard access/)).toBeVisible();
    const reportPermission = settingsMocks.listenForAutoPastePermission.mock.calls[0][0];
    reportPermission("requesting");
    expect(await screen.findByText(/Waiting for your desktop to confirm keyboard access/)).toBeVisible();
    reportPermission("ready");
    expect(await screen.findByText("Keyboard access is enabled.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Allow keyboard access" })).toBeNull();

    reportPermission("needsPermission");
    await user.click(await screen.findByRole("button", { name: "Allow keyboard access" }));
    expect(settingsMocks.requestAutoPastePermission).toHaveBeenCalledOnce();
  });

  it.each(["Preferences", "Recorder"])("cancels an armed shortcut test when switching to %s", async (destination) => {
    const user = userEvent.setup();
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      state: "active", source: "default", requestedShortcut: "Ctrl+Alt+A", activeShortcut: "Ctrl+Alt+A", detail: null
    });
    shortcutMocks.testRecordingShortcut.mockResolvedValue(undefined);
    shortcutMocks.cancelRecordingShortcutTest.mockResolvedValue(undefined);
    render(Page);
    const navigation = workspaceNavigation();
    await user.click(navigation.getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    await user.click(await screen.findByRole("button", { name: "Test shortcut" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancel test" })).toBeEnabled());

    const target = destination === "Recorder" ? navigation : settingsNavigation();
    await user.click(target.getByRole("button", { name: destination }));
    expect(shortcutMocks.cancelRecordingShortcutTest).toHaveBeenCalledTimes(1);
  });

  it("shows only connected microphones and returns to the saved input after reconnecting", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    const backup = {
      name: "backup",
      label: "Backup USB Audio Interface Input Channel for Conference Recording (Analog Stereo)",
      isDefault: false
    };
    const systemDefault = { name: "built-in", label: "Built-in Mic", isDefault: true };
    const saved = { name: "usb", label: "USB Mic", isDefault: false };
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings(),
      selectedMicrophone: saved.name
    });
    recordingMocks.listRecordingInputDevices.mockResolvedValue([backup, systemDefault]);
    recordingMocks.startRecording.mockResolvedValue({ id: "session-1", inputDeviceName: systemDefault.label });
    const mounted = render(Page);
    const sidebar = workspaceNavigation();

    try {
      await user.click(sidebar.getByRole("button", { name: "Settings" }));
      await user.click(settingsNavigation().getByRole("button", { name: "Audio input" }));

      expect(await screen.findByText("Saved microphone disconnected. Using Built-in Mic.")).toBeVisible();
      const microphone = screen.getByRole("button", { name: "Microphone" });
      expect(microphone).toHaveTextContent("Built-in Mic");
      await user.click(microphone);
      expect(screen.getByRole("option", { name: "Built-in Mic" })).toHaveAttribute("aria-selected", "true");
      expect(screen.getByRole("option", { name: backup.label })).toBeVisible();
      expect(screen.queryByRole("option", { name: "USB Mic" })).toBeNull();

      await user.click(sidebar.getByRole("button", { name: "Recorder" }));
      const start = await screen.findByRole("button", { name: "Start recording" });
      expect(start).toBeEnabled();
      await user.click(start);
      expect(recordingMocks.startRecording).toHaveBeenCalledWith();

      await user.click(sidebar.getByRole("button", { name: "Settings" }));
      publishRecordingUpdate({ kind: "inputDevices", value: [backup, systemDefault, saved] });

      await waitFor(() => expect(screen.getByRole("button", { name: "Microphone" })).toHaveTextContent("USB Mic"));
      expect(screen.queryByText(/Saved microphone disconnected/)).toBeNull();
      expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
    } finally {
      mounted.unmount();
    }
  });

  it("disables recording and hides the microphone picker when there are no live inputs", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    recordingMocks.listRecordingInputDevices.mockResolvedValue([]);
    render(Page);

    expect(await screen.findByText("Connect a microphone to start recording.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Start recording" })).toBeDisabled();

    await user.click(within(screen.getByRole("complementary")).getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Audio input" }));
    expect(await screen.findByText("No microphones are available right now.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Microphone" })).toBeNull();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
  });

  it("shows a native startup failure while a microphone is still available", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    recordingMocks.startRecording.mockRejectedValue("failed to start recording: microphone is busy");
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);

    expect(await screen.findByRole("alert")).toHaveTextContent("Recording could not start: microphone is busy.");
    expect(start).toBeEnabled();
  });

  it("loads history, shows transcript details, and clears the list", async () => {
    const user = userEvent.setup();

    render(Page);

    await screen.findByRole("heading", { name: "Recorder" });
    await user.click(screen.getByRole("button", { name: "History" }));

    expect(await screen.findByRole("heading", { name: "History" })).toBeTruthy();
    expect(screen.getAllByText("Copied to clipboard").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Audio retained").length).toBeGreaterThan(0);

    const historyEntryButton = (await screen.findAllByRole("button", {
      name: /First transcript line/i
    }))[0];
    await user.click(historyEntryButton);

    expect(await screen.findByText(/Full transcript body/)).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Clear all" }));

    expect(await screen.findByText("No saved transcripts yet.")).toBeTruthy();
    expect(historyMocks.clearHistory).toHaveBeenCalledTimes(1);
  });

  it("restores separate Whisper and cloud language choices after reopening SpeakeX", async () => {
    const user = userEvent.setup();
    let stored = toStoredAppSettings(createDefaultAppSettings());
    settingsMocks.loadAppSettings.mockImplementation(async () => normalizeStoredAppSettings(stored));
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => {
      stored = toStoredAppSettings(settings);
      return normalizeStoredAppSettings(stored);
    });
    historyMocks.getHistory.mockResolvedValue([
      { ...createHistorySummary("entry-ja", "Japanese transcript"), language: "ja" }
    ]);
    historyMocks.getTranscription.mockResolvedValue({
      ...createHistoryEntry("entry-ja", "Japanese transcript"),
      language: "ja"
    });

    const firstLaunch = render(Page);
    const openSettings = () =>
      user.click(within(screen.getByRole("complementary")).getByRole("button", { name: "Settings" }));
    const language = () => screen.getByRole<HTMLSelectElement>("combobox", { name: "Language" });
    const languageValues = () => Array.from(language().options, (option) => option.value);
    const provider = () => screen.getByRole("combobox", { name: "Provider" });

    await openSettings();
    await waitFor(() => {
      expect(language()).toHaveValue("auto");
      expect(language().options[0]).toHaveTextContent("Auto-detect (Japanese)");
      expect(languageValues()).toEqual(["auto", "en", "ja", "es"]);
    });
    await user.selectOptions(language(), "ja");
    await user.selectOptions(screen.getByRole("combobox", { name: "Model" }), "tiny-q5_1");
    expect(languageValues()).toEqual(["auto", "en", "ja", "es"]);
    expect(language()).toHaveValue("ja");

    await user.selectOptions(provider(), "openai");
    expect(language()).toHaveValue("auto");
    expect(languageValues()).toEqual(["auto", "en-US", "pt-BR"]);
    await user.selectOptions(language(), "pt-BR");
    await user.selectOptions(provider(), "local-whisper");
    await waitFor(() => {
      expect(language()).toHaveValue("ja");
      expect(stored).toMatchObject({
        transcription_provider: "local-whisper",
        default_language: "pt-BR",
        whisper_language: "ja",
        whisper_model: "tiny-q5_1"
      });
    });

    firstLaunch.unmount();
    render(Page);
    await openSettings();
    await waitFor(() => expect(language()).toHaveValue("ja"));

    await user.selectOptions(provider(), "openai");
    expect(language()).toHaveValue("pt-BR");
  });

  it("starts and discards a recording from the recording screen", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");

    render(Page);

    await screen.findByRole("heading", { name: "Recorder" });
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);

    await waitFor(() => {
      expect(recordingMocks.startRecording).toHaveBeenCalledWith();
    });

    await user.click(screen.getByRole("button", { name: "Discard recording" }));

    await waitFor(() => {
      expect(recordingMocks.cancelRecording).toHaveBeenCalledTimes(1);
    });

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Start recording" })).toBeTruthy();
    });
  });

  it("requires an explicit action to start the microphone", async () => {
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);
    const prompt = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(prompt).toBeEnabled());
    prompt.focus();

    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
    await userEvent.click(prompt);
    await waitFor(() => expect(recordingMocks.startRecording).toHaveBeenCalledTimes(1));
  });

  it("keeps one capture button and uses the elapsed time from the native recorder", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    expect(document.querySelector("canvas")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Elapsed time")).not.toBeInTheDocument();
    await user.click(start);

    expect(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" })).toBe(start);
    publishRecordingUpdate({ kind: "status", value: {
      phase: "recording", activeSessionId: "session-1", inputDeviceName: "USB Mic", elapsedMs: 61_000, inputPeak: 12_000,
      remainingMs: 839_000, maxDurationMs: 900_000, limitReached: false, lastCompletedSessionId: null
    } });
    await waitFor(() => expect(screen.getByLabelText("Elapsed time")).toHaveTextContent("01:01"));
    expect(document.querySelector("canvas")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("15:00 max")).toBeVisible();
  });

  it("blocks a new recording when no provider is selected", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: null });
    render(Page);

    expect(await screen.findByText("Choose a transcription provider to start recording.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Choose provider" }));
    expect(screen.getByRole("heading", { name: "Transcription" })).toBeVisible();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
    expect(settingsMocks.getTranscriptionProviderReadiness).not.toHaveBeenCalled();
  });

  it("opens the OpenAI credential field from Recorder and only unlocks after the key is saved", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: "openai" });
    secretStoreMocks.saveProviderApiKey.mockRejectedValueOnce(new Error("Secure storage is unavailable"));
    render(Page);

    const configure = await screen.findByRole("button", { name: "Configure OpenAI" });
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(configure);
    const dialog = await screen.findByRole("dialog", { name: "Configure OpenAI" });
    const controls = within(dialog);
    const key = controls.getByLabelText("OpenAI API key");
    expect(key).toHaveAttribute("type", "password");
    expect(key).toHaveFocus();
    expect(controls.getByRole("button", { name: "Save key" })).toBeDisabled();
    await user.type(key, "cancelled-example-key");
    await user.click(controls.getByRole("button", { name: "Cancel" }));
    expect(secretStoreMocks.saveProviderApiKey).not.toHaveBeenCalled();

    await user.click(configure);
    const reopened = within(await screen.findByRole("dialog", { name: "Configure OpenAI" }));
    expect(reopened.getByLabelText("OpenAI API key")).toHaveValue("");
    await user.type(reopened.getByLabelText("OpenAI API key"), "openai-example-key");
    await user.click(reopened.getByRole("button", { name: "Save key" }));
    expect(await reopened.findByText(/Secure storage is unavailable/i)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(reopened.getByRole("button", { name: "Save key" }));

    const start = await screen.findByRole("button", { name: "Start recording" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(start).toBeEnabled();
    expect(start).toHaveFocus();
    expect(secretStoreMocks.saveProviderApiKey).toHaveBeenLastCalledWith("openai", "openai-example-key");
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
  });

  it("lets an active recording stop locally after its provider is removed", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" });
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.selectOptions(await screen.findByLabelText("Provider"), "");
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));

    expect(await screen.findByText("Recorded audio")).toBeTruthy();
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();
  });

  it("shows a recording completed through a native shortcut without uploading it", async () => {
    recordingMocks.getRecordingStatus.mockResolvedValue({
      phase: "idle",
      activeSessionId: null,
      inputDeviceName: null,
      elapsedMs: null,
    inputPeak: null,
      remainingMs: null,
      maxDurationMs: 900_000,
      limitReached: false,
      lastCompletedSessionId: "shortcut-session"
    });
    render(Page);

    expect(await screen.findByText("Recorded audio")).toBeTruthy();
    expect(recordingMocks.getCompletedRecording).toHaveBeenCalledWith("shortcut-session");
    expect(recordingMocks.stopRecording).not.toHaveBeenCalled();
    expect(transcriptionMocks.getCompletedTranscriptionStatus).toHaveBeenCalledWith("shortcut-session");
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();
  });

  it("requires an explicit upload action after switching providers on an existing transcription", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: "gemini" });
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Gemini" }));
    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");

    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.selectOptions(screen.getByLabelText("Provider"), "openai");
    expect(await screen.findByLabelText("OpenAI API key saved")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Recorder" }));

    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledTimes(1);
    await user.click(await screen.findByRole("button", { name: "Transcribe with OpenAI instead" }));
    await waitFor(() => expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenNthCalledWith(
      2, "session-1", { kind: "switchProvider", provider: "openai" }
    ));
  });

  it("configures an OpenRouter model and key, then submits through the shared recording workflow", async () => {
    const user = userEvent.setup();
    transcriptionMocks.runCompletedRecordingTranscription.mockImplementation(async (_sessionId, submission) => ({
      transcript: {
        text: "OpenRouter transcription",
        provider: submission.expectedProvider,
        model: "google/gemini-3.5-transcribe",
        language: "pt",
        durationMs: 42_000
      },
      remoteCleanupError: null,
      historyId: null,
      historySaved: false,
      historyError: null,
      copiedToClipboard: false,
      clipboardError: null,
      pastedToActiveInput: false,
      pasteError: null,
      audioDeleted: false,
      audioDeleteError: null,
      retainedAudioPath: "/tmp/session-1.wav"
    }));
    render(Page);

    await user.click(await screen.findByRole("button", { name: "Settings" }));
    await user.selectOptions(screen.getByLabelText("Provider"), "openrouter");
    const model = await screen.findByLabelText("Model");
    expect(model).toHaveValue("openai/gpt-transcribe");
    await user.selectOptions(model, "google/gemini-3.5-transcribe");
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ provider: "openrouter", openRouterModel: "google/gemini-3.5-transcribe" })
    ));
    expect(settingsMocks.getTranscriptionProviderReadiness).toHaveBeenCalledWith("openrouter", null);

    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    expect(await screen.findByRole("button", { name: "Configure OpenRouter" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));

    await user.type(screen.getByLabelText("OpenRouter API key"), "openrouter-example-key");
    await user.click(screen.getByRole("button", { name: "Save key" }));
    expect(await screen.findByLabelText("OpenRouter API key saved")).toBeTruthy();
    expect(secretStoreMocks.saveProviderApiKey).toHaveBeenCalledWith("openrouter", "openrouter-example-key");

    await user.click(screen.getByRole("button", { name: "Recorder" }));
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with OpenRouter" }));
    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("OpenRouter transcription");
    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledWith(
      "session-1", { kind: "transcribe", expectedProvider: "openrouter" }
    );
  });

  it("blocks recording until the selected Whisper model finishes installing", async () => {
    const user = userEvent.setup();
    const installedModels = new Set<string>();
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async (_provider, model) =>
      installedModels.has(model ?? "base-q5_1") ? "ready" : "missingLocalModel"
    );
    let failDownload: (error: string) => void = () => {};
    settingsMocks.installWhisperModel
      .mockImplementationOnce((_model, onProgress) => {
        onProgress({ downloadedBytes: 16_076_337, totalBytes: 32_152_673 });
        return new Promise<void>((_, reject) => { failDownload = reject; });
      })
      .mockImplementationOnce(async (model) => { installedModels.add(model); });

    render(Page);

    expect(await screen.findByRole("button", { name: "Install Whisper Base" })).toBeVisible();
    expect(settingsMocks.getTranscriptionProviderReadiness).toHaveBeenCalledWith("local-whisper", null);
    expect(settingsMocks.installWhisperModel).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Change provider" }));
    expect(screen.queryByLabelText(/API key/iu)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Provider")).toHaveValue("local-whisper");
    expect(screen.getByLabelText("Model")).toHaveValue("base-q5_1");
    await user.selectOptions(screen.getByLabelText("Model"), "tiny-q5_1");
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Install Whisper Tiny" }));
    expect(await screen.findByRole("heading", { name: "Installing Whisper Tiny" })).toBeVisible();
    expect(screen.getByRole<HTMLProgressElement>("progressbar", { name: "Whisper model download" }).value).toBe(50);
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();

    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    expect(screen.getByLabelText("Model")).toBeDisabled();
    expect(screen.getByText("Downloading model… 50%")).toBeVisible();
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    expect(screen.getByRole("heading", { name: "Installing Whisper Tiny" })).toBeVisible();
    failDownload("The model download could not be completed.");

    expect(await screen.findByText("The model download could not be completed.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Install Whisper Tiny" }));

    const readyStart = await screen.findByRole("button", { name: "Start recording" });
    expect(settingsMocks.getTranscriptionProviderReadiness).toHaveBeenLastCalledWith("local-whisper", "tiny-q5_1");
    expect(secretStoreMocks.saveProviderApiKey).not.toHaveBeenCalled();
    await waitFor(() => expect(readyStart).toBeEnabled());
    await user.click(readyStart);
    expect(recordingMocks.startRecording).toHaveBeenCalledTimes(1);
  });

  it("shows remote cleanup warnings and offers a local retry alongside the transcript", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: "gemini" });
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    transcriptionMocks.runCompletedRecordingTranscription.mockResolvedValueOnce({
      transcript: { text: "Recovered text", provider: "gemini", model: null, language: null, durationMs: 42_000 },
      remoteCleanupError: "Gemini file deletion could not be confirmed.",
      historyId: null,
      historySaved: false,
      historyError: "Could not save transcription history.",
      copiedToClipboard: false,
      clipboardError: null,
      pastedToActiveInput: false,
      pasteError: null,
      audioDeleted: false,
      audioDeleteError: null,
      retainedAudioPath: "/tmp/session-1.wav"
    });

    render(Page);
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Gemini" }));

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Recovered text");
    expect(screen.getByRole("status")).toHaveTextContent("Gemini file deletion could not be confirmed.");
    const retry = screen.getByRole("button", { name: "Retry local save" });
    transcriptionMocks.getCompletedTranscriptionStatus.mockResolvedValueOnce({
      attemptedProvider: "gemini", hasAudio: true, hasResult: true, canRetryLocalSteps: true
    });
    await user.click(retry);

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");
    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenNthCalledWith(2, "session-1", { kind: "retryLocal" });
  });

  it("copies the edited transcript and keeps the draft if the next recording fails to start", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: "gemini" });
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Gemini" }));
    const editor = await screen.findByRole("textbox", { name: "Transcript" });
    expect(screen.getAllByRole("textbox")).toHaveLength(1);
    await fireEvent.input(editor, { target: { value: "Edited text for the clipboard." } });

    const navigation = within(screen.getByRole("navigation", { name: "Workspace" }));
    await user.click(navigation.getByRole("button", { name: "History" }));
    await user.click(navigation.getByRole("button", { name: "Recorder" }));
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveValue("Edited text for the clipboard.");

    await user.click(screen.getByRole("button", { name: "Record again" }));
    expect(screen.getByRole("button", { name: "Start new recording" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(recordingMocks.startRecording).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Copy text" }));
    expect(transcriptionMocks.copyTranscript).toHaveBeenCalledWith("Edited text for the clipboard.");
    expect(await screen.findByText("Copied to clipboard")).toBeVisible();
    recordingMocks.startRecording.mockRejectedValueOnce("failed to start recording: microphone is busy");
    await user.click(screen.getByRole("button", { name: "Record again" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("microphone is busy");
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveValue("Edited text for the clipboard.");

    await user.click(screen.getByRole("button", { name: "Record again" }));
    expect(await screen.findByRole("button", { name: "Stop and transcribe with Gemini" })).toBeVisible();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("shows the detected language inside the auto-detect option label", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), provider: "gemini" });
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");

    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);

    await waitFor(() => {
      expect(recordingMocks.startRecording).toHaveBeenCalledWith();
    });

    await user.click(screen.getByRole("button", { name: "Stop and transcribe with Gemini" }));

    await waitFor(() => {
      expect(recordingMocks.stopRecording).toHaveBeenCalledTimes(1);
    });

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");

    await user.click(screen.getAllByRole("button", { name: "Settings" })[0]);

    expect(await screen.findByText("Auto-detect (English (US))")).toBeTruthy();
  });

  it("manages settings actions for Gemini, audio retention, and shortcuts", async () => {
    const user = userEvent.setup();
    const persistedSettings = {
      ...createDefaultAppSettings(),
      provider: "gemini",
      shortcut: "CommandOrControl+Alt+A"
    };

    settingsMocks.loadAppSettings.mockResolvedValue(persistedSettings);
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      state: "active",
      source: "saved",
      requestedShortcut: "CommandOrControl+Alt+A",
      activeShortcut: "CommandOrControl+Alt+A",
      detail: null
    });

    render(Page);

    await screen.findByRole("heading", { name: "Recorder" });
    await user.click(screen.getAllByRole("button", { name: "Settings" })[0]);

    expect(screen.getByLabelText("Gemini API key saved")).toBeTruthy();

    await user.selectOptions(screen.getByRole("combobox", { name: "Language" }), "pt-BR");

    const updatedSettings = {
      ...persistedSettings,
      defaultLanguage: "pt-BR"
    };

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith(updatedSettings);
    });

    const apiKeyInput = await screen.findByPlaceholderText("••••••••••••");
    await user.type(apiKeyInput, "api-key-123");
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    const search = screen.getByRole("searchbox", { name: "Search settings" });
    await user.type(search, "api-key-123");
    expect(screen.getByText("No matching settings.")).toBeVisible();
    await user.clear(search);
    await user.type(search, "api key{Enter}");
    const restoredApiKeyInput = screen.getByLabelText("Gemini API key", { selector: "input" });
    expect(restoredApiKeyInput).toHaveFocus();
    expect(restoredApiKeyInput).toHaveValue("api-key-123");
    await user.click(screen.getByRole("button", { name: "Replace saved key" }));

    await waitFor(() => {
      expect(secretStoreMocks.saveProviderApiKey).toHaveBeenCalledWith("gemini", "api-key-123");
    });

    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    const shortcutCapture = screen.getByRole("button", { name: "Recording shortcut" });
    await user.click(shortcutCapture);
    await user.tab({ shift: true });
    expect(shortcutCapture).not.toHaveFocus();
    await user.click(shortcutCapture);
    await fireEvent.keyDown(shortcutCapture, {
      key: "r",
      code: "KeyR",
      ctrlKey: true,
      altKey: true
    });
    await user.click(screen.getByRole("button", { name: "Save and activate" }));

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        shortcut: "CommandOrControl+Alt+R"
      });
    });
    expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith("CommandOrControl+Alt+R");

    await user.click(screen.getByRole("button", { name: "Toggle auto-paste outside SpeakeX" }));

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        shortcut: "CommandOrControl+Alt+R",
        pasteAfterShortcutRecording: true
      });
    });

    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    await user.click(screen.getByRole("button", { name: "Toggle save audio files" }));

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        saveAudioFiles: true,
        shortcut: "CommandOrControl+Alt+R",
        pasteAfterShortcutRecording: true
      });
    });

    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    await user.click(screen.getByRole("button", { name: "Apply saved shortcut" }));

    await waitFor(() => {
      expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith("CommandOrControl+Alt+R");
    });

    await user.click(screen.getByRole("button", { name: "Remove shortcut" }));

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        saveAudioFiles: true,
        pasteAfterShortcutRecording: true,
        shortcut: null
      });
    });
    expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith(null);

    await user.click(settingsNavigation().getByRole("button", { name: "Transcription" }));
    await user.click(screen.getByRole("button", { name: "Remove saved key" }));

    await waitFor(() => {
      expect(secretStoreMocks.clearProviderApiKey).toHaveBeenCalledTimes(1);
    });
  });
});
