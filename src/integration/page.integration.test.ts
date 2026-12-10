import { beforeEach, describe, expect, it, vi } from "vitest";
import { tick } from "svelte";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import "@testing-library/jest-dom/vitest";

import { createDefaultAppSettings, normalizeStoredAppSettings, toStoredAppSettings } from "$lib/settings/schema";
import type { LivePreviewUpdate, RecordingUpdate } from "$lib/native/recording";
import type { RunCompletedRecordingTranscriptionResult } from "$lib/native/transcription";
import Page from "../routes/+page.svelte";

const historyMocks = vi.hoisted(() => ({
  clearHistory: vi.fn(),
  deleteTranscription: vi.fn(),
  getHistory: vi.fn(),
  getHistoryAudio: vi.fn(),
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
  cancelRecordingShortcutTest: vi.fn(),
  setRecordingShortcutCaptureActive: vi.fn()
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
const logsMocks = vi.hoisted(() => ({
  clearErrorLogs: vi.fn(),
  createErrorLog: vi.fn(),
  getErrorLogs: vi.fn()
}));

vi.mock("$lib/native/history", () => ({
  clearHistory: historyMocks.clearHistory,
  deleteTranscription: historyMocks.deleteTranscription,
  getHistory: historyMocks.getHistory,
  getHistoryAudio: historyMocks.getHistoryAudio,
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
    maxDurationMs: 900_000,
    limitReached: false,
    limitReason: null
  };
}

function createTranscriptionResult(): RunCompletedRecordingTranscriptionResult {
  return {
    transcript: {
      text: "Transcript ready",
      provider: "local-whisper",
      model: "base-q5_1",
      language: "en",
      durationMs: 42_000
    },
    remoteCleanupError: null,
    historyId: "entry-3",
    historySaved: true,
    historyError: null,
    copiedToClipboard: true,
    clipboardError: null,
    pastedToActiveInput: false,
    pasteError: null,
    audioDeleted: false,
    audioDeleteError: null,
    retainedAudioPath: "/tmp/entry-3.wav"
  };
}

const workspaceNavigation = () => within(screen.getByRole("navigation", { name: "Workspace" }));
const settingsNavigation = () => within(screen.getByRole("navigation", { name: "Settings sections" }));

async function openOptionMenu(user: UserEvent, label: string) {
  const trigger = await screen.findByRole("button", { name: label });
  await waitFor(() => expect(trigger).toBeEnabled());
  await user.click(trigger);
  return within(await screen.findByRole("listbox", { name: label }));
}

async function chooseMenuOption(user: UserEvent, label: string, option: string) {
  const menu = await openOptionMenu(user, label);
  await user.click(menu.getByRole("option", { name: option }));
}

describe("+page integration", () => {
  let publishRecordingUpdate: (update: RecordingUpdate) => void;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.removeItem("speakex.theme");
    localStorage.setItem("speakex.first-steps", JSON.stringify({ step: 0, exit: "deferred", hasTranscript: false }));

    settingsMocks.loadAppSettings.mockResolvedValue(createDefaultAppSettings());
    settingsMocks.getAutoPastePermission.mockResolvedValue("native");
    settingsMocks.installWhisperModel.mockResolvedValue(undefined);
    settingsMocks.listenForAutoPastePermission.mockResolvedValue(() => undefined);
    settingsMocks.requestAutoPastePermission.mockResolvedValue(undefined);
    settingsMocks.listTranscriptionProviders.mockResolvedValue([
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
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("missingLocalModel");
    shortcutMocks.setRecordingShortcutCaptureActive.mockResolvedValue(undefined);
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
      inputDeviceName: "USB Mic",
      maxDurationMs: 900_000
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
      limitReason: null,
      lastCompletedSessionId: null
    });
    historyMocks.getHistory.mockResolvedValue([
      createHistorySummary("entry-1", "First transcript line\nFull transcript body"),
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
    transcriptionMocks.runCompletedRecordingTranscription.mockResolvedValue(createTranscriptionResult());
  });

  it("downloads the chosen model once and transcribes a recording inside First steps", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    let installed = false;
    let finishInstall = () => {};
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async (_provider, model) =>
      installed && model === "tiny-q5_1" ? "ready" : "missingLocalModel"
    );
    settingsMocks.installWhisperModel.mockRejectedValueOnce("Download interrupted. Try again.")
      .mockImplementation(async (_model, onProgress) => {
      onProgress({ downloadedBytes: 25, totalBytes: 100 });
      await new Promise<void>((resolve) => { finishInstall = resolve; });
      installed = true;
    });

    const firstLaunch = render(Page);
    expect(await screen.findByRole("heading", { name: "Set up live transcription" })).toBeVisible();
    expect(screen.queryByRole("navigation", { name: "SpeakeX sections" })).toBeNull();
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
    const model = await screen.findByRole("button", { name: "Whisper model" });
    model.focus();
    await user.keyboard("{ArrowDown}");
    const modelMenu = await screen.findByRole("listbox", { name: "Whisper model" });
    const base = within(modelMenu).getByRole("option", { name: /Whisper Base/ });
    expect(base).toHaveAttribute("aria-selected", "true");
    expect(base).toHaveFocus();
    await user.keyboard("{ArrowUp}{Escape}");
    expect(model).toHaveFocus();
    expect(model).toHaveTextContent("Whisper Base");
    await user.keyboard("{ArrowDown}{ArrowUp}{Enter}");
    expect(model).toHaveTextContent("Whisper Tiny");
    await user.click(await screen.findByRole("button", { name: "Install & continue" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Download interrupted. Try again.");
    await user.click(await screen.findByRole("button", { name: "Retry & continue" }));
    expect(await screen.findByRole("progressbar", { name: "Whisper model download" })).toHaveValue(25);
    const downloading = screen.getByRole("button", { name: "Downloading…" });
    expect(downloading).toBeDisabled();
    expect(model).toBeDisabled();
    await user.click(downloading);
    expect(settingsMocks.installWhisperModel).toHaveBeenCalledTimes(2);
    expect(settingsMocks.installWhisperModel).toHaveBeenLastCalledWith("tiny-q5_1", expect.any(Function));
    finishInstall();

    const microphoneHeading = await screen.findByRole("heading", { name: "Let’s hear your voice" });
    await waitFor(() => expect(microphoneHeading).toHaveFocus());
    expect(screen.getByRole("button", { name: "Input device" })).toHaveTextContent("System default · USB Mic");
    await chooseMenuOption(user, "Input device", "USB Mic");
    expect(settingsMocks.saveAppSettings).toHaveBeenLastCalledWith(expect.objectContaining({ selectedMicrophone: "USB Mic" }));
    await user.click(screen.getByRole("button", { name: "Start recording" }));
    const stop = await screen.findByRole("button", { name: "Stop and transcribe" });
    expect(screen.getByRole("button", { name: "Input device" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Back" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Set up later" })).toBeDisabled();
    await user.click(stop);
    expect(await screen.findByRole("region", { name: "Your transcript" })).toHaveTextContent("Transcript ready");
    expect(screen.getByRole("heading", { name: "Let’s hear your voice" })).toBeVisible();
    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledWith(
      "session-1", { kind: "transcribe", expectedProvider: "local-whisper" }
    );
    await user.click(screen.getByRole("button", { name: "Copy text" }));
    expect(transcriptionMocks.copyTranscript).toHaveBeenCalledWith("Transcript ready");

    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(screen.getByRole("button", { name: "Skip" }));
    expect(await screen.findByRole("heading", { name: "You’re ready to speak" })).toBeVisible();
    expect(screen.getByText("Transcribed")).toBeVisible();
    expect(screen.getByText("Not enabled")).toBeVisible();
    expect(shortcutMocks.applyRecordingShortcut).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Get started" }));
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");

    firstLaunch.unmount();
    render(Page);
    expect(screen.queryByRole("region", { name: "First steps" })).toBeNull();
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    await user.click(screen.getByRole("button", { name: "Open First steps" }));
    expect(await screen.findByRole("heading", { name: "Set up live transcription" })).toBeVisible();
  });

  it("keeps the chosen local model on Back and resumes deferred First steps", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    let persisted = { ...createDefaultAppSettings(), provider: "openrouter" };
    settingsMocks.loadAppSettings.mockImplementation(async () => persisted);
    settingsMocks.saveAppSettings.mockImplementation(async (next) => persisted = next);
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");

    const page = render(Page);
    expect(await screen.findByRole("heading", { name: "Set up live transcription" })).toBeVisible();
    expect(screen.queryByRole("radio", { name: /cloud/i })).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/API key/i)).not.toBeInTheDocument();
    const options = await openOptionMenu(user, "Whisper model");
    await user.click(options.getByRole("option", { name: /Whisper Tiny/ }));
    await waitFor(() => expect(persisted).toMatchObject({ provider: "local-whisper", whisperModel: "tiny-q5_1" }));
    await user.click(await screen.findByRole("button", { name: "Continue" }));
    await screen.findByRole("heading", { name: "Let’s hear your voice" });
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("button", { name: "Whisper model" })).toHaveTextContent("Whisper Tiny");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(screen.getByRole("button", { name: "Set up later" }));
    expect(screen.queryByRole("region", { name: "First steps" })).toBeNull();
    expect(screen.getByRole("heading", { name: "Recorder" })).toHaveFocus();
    expect(JSON.parse(localStorage.getItem("speakex.first-steps") ?? "{}")).toMatchObject({ step: 1, exit: "deferred" });

    page.unmount();
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    await user.click(screen.getByRole("button", { name: "Open First steps" }));
    expect(await screen.findByRole("heading", { name: "Let’s hear your voice" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Skip test" })).toBeEnabled();
  });

  it("captures and cancels shortcut drafts inline and only requests paste access on demand", async () => {
    const user = userEvent.setup();
    localStorage.setItem("speakex.first-steps", JSON.stringify({ step: 2, exit: null, hasTranscript: false }));
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    settingsMocks.getAutoPastePermission.mockResolvedValue("needsPermission");
    shortcutMocks.testRecordingShortcut.mockResolvedValue(undefined);
    render(Page);
    expect(await screen.findByRole("heading", { name: "Your voice, anywhere" })).toBeVisible();
    const change = screen.getByRole("button", { name: "Change shortcut" });
    const capture = screen.getByRole("button", { name: "Capture shortcut keys" });

    await user.click(change);
    await waitFor(() => expect(capture).toHaveFocus());
    await fireEvent.keyDown(capture, { key: "k", code: "KeyK" });
    expect(screen.getByText(/Add Ctrl\/Cmd/)).toBeVisible();
    await fireEvent.keyDown(capture, { key: "Alt", altKey: true });
    expect(within(capture).getByText("Alt")).toHaveClass("pressed");
    await fireEvent.keyDown(capture, { key: "k", code: "KeyK", ctrlKey: true, altKey: true });
    expect(within(capture).getByText("K")).toHaveClass("pressed");
    await user.keyboard("{Escape}");
    expect(within(capture).getByText("A")).toBeVisible();
    expect(shortcutMocks.applyRecordingShortcut).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Change shortcut" }));
    await waitFor(() => expect(capture).toHaveFocus());
    await fireEvent.keyDown(capture, { key: "k", code: "KeyK", ctrlKey: true, altKey: true });
    await user.keyboard("{Enter}");
    await user.click(screen.getByRole("button", { name: "Activate shortcut" }));
    await waitFor(() => expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledExactlyOnceWith("CommandOrControl+Alt+K"));
    expect(shortcutMocks.setRecordingShortcutCaptureActive.mock.calls).toEqual([[true], [false], [true], [false]]);
    await user.click(await screen.findByRole("button", { name: "Test shortcut" }));
    shortcutMocks.testRecordingShortcut.mock.calls[0][0]("received");
    expect(await screen.findByText("Shortcut received from another app.")).toBeVisible();
    expect(settingsMocks.requestAutoPastePermission).not.toHaveBeenCalled();

    expect(screen.getByRole("radio", { name: "Insert automatically" })).toBeChecked();
    expect(await screen.findByText(/clipboard until you allow keyboard access/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Allow keyboard access" }));
    expect(settingsMocks.requestAutoPastePermission).toHaveBeenCalledOnce();
    const reportPermission = settingsMocks.listenForAutoPastePermission.mock.calls[0][0];
    reportPermission("ready");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Allow keyboard access" })).toBeNull());
    await user.click(screen.getByRole("radio", { name: "Clipboard only" }));
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ externalTranscriptDelivery: "clipboard" })
    ));
    expect(recordingMocks.startRecording).not.toHaveBeenCalled();
  });

  it("keeps an active shortcut and its saved preference when replacement fails", async () => {
    const user = userEvent.setup();
    localStorage.setItem("speakex.first-steps", JSON.stringify({ step: 2, exit: null, hasTranscript: false }));
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    settingsMocks.loadAppSettings.mockResolvedValue({ ...createDefaultAppSettings(), shortcut: "Ctrl+Alt+S" });
    shortcutMocks.getRecordingShortcutStatus.mockResolvedValue({
      state: "active", source: "saved", requestedShortcut: "Ctrl+Alt+S", activeShortcut: "Ctrl+Alt+S", detail: null
    });
    shortcutMocks.applyRecordingShortcut.mockRejectedValueOnce("That shortcut is unavailable. Choose a different combination.");
    render(Page);

    await user.click(await screen.findByRole("button", { name: "Use default" }));
    await user.click(screen.getByRole("button", { name: "Activate shortcut" }));
    expect(await screen.findByText("That shortcut is unavailable. Choose a different combination.")).toBeVisible();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Skip" }));
    expect(await screen.findByRole("heading", { name: "You’re ready to speak" })).toBeVisible();
    expect(screen.getByText("S", { selector: "kbd" })).toBeVisible();
    expect(screen.getByText("Skipped")).toBeVisible();
  });

  it("advances a step only once for rapid repeated navigation", async () => {
    localStorage.removeItem("speakex.first-steps");
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);
    const next = await screen.findByRole("button", { name: "Continue" });
    await waitFor(() => expect(next).toBeEnabled());
    next.click();
    next.click();
    expect(await screen.findByRole("heading", { name: "Let’s hear your voice" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Skip test" })).toBeEnabled();
  });

  it("keeps an incomplete deferred download on step one after it finishes in the background", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("speakex.first-steps");
    let finishInstall = () => {};
    let installed = false;
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async () =>
      installed ? "ready" : "missingLocalModel"
    );
    settingsMocks.installWhisperModel.mockImplementation(async () => {
      await new Promise<void>((resolve) => { finishInstall = resolve; });
      installed = true;
    });
    render(Page);
    await user.click(await screen.findByRole("button", { name: "Install & continue" }));
    await user.click(screen.getByRole("button", { name: "Set up later" }));
    finishInstall();
    expect(await screen.findByRole("button", { name: "Start recording" })).toBeVisible();
    expect(JSON.parse(localStorage.getItem("speakex.first-steps") ?? "{}")).toMatchObject({ step: 0, exit: "deferred" });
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
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveAttribute("readonly");

    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));

    expect(await screen.findByRole("heading", { name: "Settings" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Transcription" })).toBeVisible();
    expect(screen.queryByText(/Preferences are stored locally/i)).not.toBeInTheDocument();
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
    await user.click(await screen.findByRole("button", { name: "Transcription settings for Local Whisper" }));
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
    const autoCopy = screen.getByRole("switch", { name: "Auto-copy transcript" });
    expect(autoCopy).toHaveFocus();
    expect(autoCopy).toHaveAccessibleDescription("Copy to clipboard after transcription");
    expect(search).toHaveValue("");
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();

    const nextValue = autoCopy.getAttribute("aria-checked") !== "true";
    await user.keyboard(" ");
    expect(autoCopy).toHaveAttribute("aria-checked", String(nextValue));
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith(
      expect.objectContaining({ autoCopy: nextValue })
    ));
  });

  it("changes the theme across the workspace and restores it when the page reopens", async () => {
    const user = userEvent.setup();
    const theme = () => screen.getByRole("button", { name: "Theme" });
    const page = render(Page);

    expect(document.documentElement).toHaveAttribute("data-theme", "dark");
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "theme{Enter}");
    expect(theme()).toHaveFocus();

    await user.keyboard("{Enter}");
    const menu = within(await screen.findByRole("listbox", { name: "Theme" }));
    expect(menu.getByRole("option", { name: "Dark", selected: true })).toHaveFocus();
    await user.keyboard("{ArrowUp}{Enter}");
    expect(theme()).toHaveAccessibleDescription("Light");
    expect(theme()).toHaveFocus();
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(document.documentElement).toHaveAttribute("data-theme", "light");

    page.unmount();
    render(Page);
    expect(document.documentElement).toHaveAttribute("data-theme", "light");
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Appearance" }));
    expect(theme()).toHaveAccessibleDescription("Light");

    await chooseMenuOption(user, "Theme", "Dark");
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

    await user.type(search, "test shortcut{Enter}");
    expect(screen.getByRole("heading", { name: "Shortcuts" })).toHaveFocus();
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

  it("defaults to automatic delivery, falls back without permission, and offers clipboard only", async () => {
    const user = userEvent.setup();
    settingsMocks.getAutoPastePermission.mockResolvedValue("needsPermission");
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));
    const automatic = screen.getByRole("radio", { name: "Insert automatically" });
    const clipboard = screen.getByRole("radio", { name: "Clipboard only" });
    expect(automatic).toBeChecked();
    expect(await screen.findByText(/clipboard until you allow keyboard access/)).toBeVisible();
    expect(settingsMocks.requestAutoPastePermission).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Allow keyboard access" }));
    expect(settingsMocks.requestAutoPastePermission).toHaveBeenCalledOnce();

    const reportPermission = settingsMocks.listenForAutoPastePermission.mock.calls[0][0];
    reportPermission("requesting");
    expect(await screen.findByText(/Waiting for your desktop to confirm keyboard access/)).toBeVisible();
    expect(automatic).toBeDisabled();
    expect(clipboard).toBeDisabled();
    reportPermission("needsPermission");
    expect(await screen.findByText(/clipboard until you allow keyboard access/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Allow keyboard access" })).toBeEnabled();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();

    reportPermission("ready");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Allow keyboard access" })).toBeNull());

    reportPermission("needsPermission");
    expect(await screen.findByRole("button", { name: "Allow keyboard access" })).toBeVisible();
    await user.click(clipboard);
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({ externalTranscriptDelivery: "clipboard" })
    ));
    expect(clipboard).toBeChecked();
    expect(screen.queryByRole("button", { name: "Allow keyboard access" })).toBeNull();
  });

  it("keeps the delivery control disabled while checking keyboard access", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings()
    });
    let finishPermissionCheck = () => {};
    settingsMocks.getAutoPastePermission.mockImplementation(() => new Promise((resolve) => {
      finishPermissionCheck = () => resolve("needsPermission");
    }));
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Shortcuts" }));

    const delivery = screen.getByRole("radio", { name: "Insert automatically" });
    expect(delivery).toBeChecked();
    expect(delivery).toBeDisabled();
    finishPermissionCheck();
    expect(await screen.findByText(/clipboard until you allow keyboard access/)).toBeVisible();
    expect(delivery).toBeEnabled();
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
    recordingMocks.startRecording.mockResolvedValue({ id: "session-1", inputDeviceName: systemDefault.label, maxDurationMs: 900_000 });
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
      expect(recordingMocks.startRecording).toHaveBeenCalledWith(true);

      await user.click(sidebar.getByRole("button", { name: "Settings" }));
      publishRecordingUpdate({ kind: "inputDevices", value: [backup, systemDefault, saved] });

      await waitFor(() => expect(screen.getByRole("button", { name: "Microphone" })).toHaveTextContent("USB Mic"));
      expect(screen.queryByText(/Saved microphone disconnected/)).toBeNull();
      expect(screen.queryByText(/microphones? ready to use/)).not.toBeInTheDocument();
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

  it("enables local history and audio together from Recent recordings", async () => {
    const user = userEvent.setup();
    let stored = createDefaultAppSettings();
    stored.recordingLimitMinutes = 30;
    settingsMocks.loadAppSettings.mockImplementation(async () => stored);
    settingsMocks.saveAppSettings.mockImplementation(async (next) => {
      stored = next;
      return stored;
    });
    historyMocks.getHistory.mockResolvedValue([]);
    const launch = render(Page);

    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(await screen.findByText("Recording history is off")).toBeVisible();
    expect(settingsMocks.saveAppSettings).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Enable history and audio" }));

    expect(await screen.findByText("No saved transcripts yet.")).toBeVisible();
    expect(settingsMocks.saveAppSettings).toHaveBeenCalledExactlyOnceWith({
      ...createDefaultAppSettings(),
      recordingLimitMinutes: 30,
      saveTranscriptionHistory: true,
      saveAudioFiles: true
    });

    launch.unmount();
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(await screen.findByText("No saved transcripts yet.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Enable history and audio" })).not.toBeInTheDocument();
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    expect(screen.getByRole("switch", { name: "Save history" })).toBeChecked();
    expect(screen.getByRole("switch", { name: "Save audio files" })).toBeChecked();
  });

  it("keeps previously saved recordings accessible and allows retrying the History opt-in", async () => {
    const user = userEvent.setup();
    let rejectSave!: (error: Error) => void;
    settingsMocks.saveAppSettings.mockImplementationOnce(() => new Promise((_, reject) => {
      rejectSave = reject;
    }));
    render(Page);

    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(await screen.findByRole("button", { name: /^First transcript line/ })).toBeVisible();
    await user.click(await screen.findByRole("button", { name: "Enable history and audio" }));
    expect(await screen.findByRole("button", { name: "Saving…" })).toBeDisabled();
    expect(settingsMocks.saveAppSettings).toHaveBeenCalledTimes(1);
    rejectSave(new Error("Unable to save preferences"));

    expect(await screen.findByRole("alert")).toHaveTextContent("Couldn’t enable recording history and audio. Try again.");
    const retry = screen.getByRole("button", { name: "Enable history and audio" });
    expect(retry).toBeEnabled();
    await user.click(retry);
    await waitFor(() => expect(retry).not.toBeInTheDocument());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^First transcript line/ })).toBeVisible();
  });

  it("shows recent recordings with collapsed details and keeps the full transcript available to copy", async () => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings(),
      saveTranscriptionHistory: true
    });

    render(Page);

    await screen.findByRole("heading", { name: "Recorder" });
    await user.click(screen.getByRole("button", { name: "History" }));

    expect(await screen.findByRole("heading", { name: "Recent recordings" })).toBeVisible();
    expect(screen.getByText("Last 20 recordings on this device")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Enable history and audio" })).not.toBeInTheDocument();
    const historyEntryButton = await screen.findByRole("button", { name: /^First transcript line/ });
    expect(historyEntryButton).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("Audio retained")).not.toBeInTheDocument();
    const row = within(historyEntryButton.closest("li")!);
    await user.click(row.getByRole("button", { name: "Copy transcript" }));
    expect(transcriptionMocks.copyTranscript).toHaveBeenCalledWith("First transcript line\nFull transcript body");
    expect(historyEntryButton).toHaveAttribute("aria-expanded", "false");

    await user.click(historyEntryButton);
    expect(historyEntryButton).toHaveAttribute("aria-expanded", "true");
    expect(row.getByText("Copied to clipboard")).toBeVisible();
    expect(row.getByText("Audio retained")).toBeVisible();
    expect(row.getByText("First transcript line Full transcript body", { selector: "pre" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "History actions" }));
    await user.click(screen.getByRole("button", { name: "Clear all" }));

    expect(await screen.findByText("No saved transcripts yet.")).toBeTruthy();
    expect(historyMocks.clearHistory).toHaveBeenCalledTimes(1);
  });

  it("restores the chosen Whisper model and language after reopening SpeakeX", async () => {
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
    const openSettings = () => user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    const language = () => screen.getByRole("button", { name: "Language" });

    await openSettings();
    await waitFor(() => expect(language()).toHaveAccessibleDescription("Auto-detect (Japanese)"));
    const menu = await openOptionMenu(user, "Language");
    expect(menu.getAllByRole("option").map((option) => option.textContent?.trim()))
      .toEqual(["Auto-detect (Japanese)", "English", "Japanese", "Spanish"]);
    await user.keyboard("jap{Enter}");
    await chooseMenuOption(user, "Model", "Whisper Tiny");
    await waitFor(() => expect(stored).toMatchObject({ whisper_language: "ja", whisper_model: "tiny-q5_1" }));

    firstLaunch.unmount();
    render(Page);
    await openSettings();
    await waitFor(() => {
      expect(language()).toHaveAccessibleDescription("Japanese");
      expect(screen.getByRole("button", { name: "Model" })).toHaveAccessibleDescription("Whisper Tiny");
    });
  });

  it("fills the field above the microphone with all live phrases and clears it on discard", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const field = screen.getByRole("textbox", { name: "Transcript" });
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    expect(field).toHaveAttribute("readonly");
    expect(field).toHaveValue("");
    expect(field.compareDocumentPosition(start) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await user.click(start);
    expect(recordingMocks.startRecording).toHaveBeenCalledWith(true);

    await screen.findByRole("heading", { name: "Recording" });
    expect(screen.getByRole("textbox", { name: "Transcript" })).toBe(field);
    const preview = (update: LivePreviewUpdate["update"], sessionId = "session-1") =>
      publishRecordingUpdate({ kind: "livePreview", value: { sessionId, update } });
    preview({ kind: "draft", stable: "", tail: "First try" });
    await waitFor(() => expect(field).toHaveValue("First try"));
    preview({ kind: "draft", stable: "First", tail: " phrase" });
    await waitFor(() => expect(field).toHaveValue("First phrase"));
    for (const text of ["First phrase.", "Second phrase.", "Third phrase.", "Fourth phrase."]) {
      preview({ kind: "phrase", text });
    }
    const completed = "First phrase. Second phrase. Third phrase. Fourth phrase.";
    preview({ kind: "draft", stable: "", tail: "Latest phrase" });
    preview({ kind: "phrase", text: "Stale phrase." }, "previous");
    await waitFor(() => expect(field).toHaveValue(completed + " Latest phrase"));
    preview({ kind: "paused" });
    await screen.findByText(/live transcription paused/i);
    expect(field).toHaveValue(completed);
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Discard recording" }));
    await screen.findByRole("button", { name: "Start recording" });
    expect(recordingMocks.cancelRecording).toHaveBeenCalledTimes(1);
    preview({ kind: "draft", stable: "", tail: "Late phrase." });
    await tick();
    expect(field).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Transcript" })).toBe(field);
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
    expect(screen.queryByRole("meter", { name: "Microphone input level" })).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Elapsed time")).not.toBeInTheDocument();
    await user.click(start);

    expect(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" })).toBe(start);
    publishRecordingUpdate({ kind: "status", value: {
      phase: "recording", activeSessionId: "session-1", inputDeviceName: "USB Mic", elapsedMs: 61_000, inputPeak: 12_000,
      remainingMs: 839_000, maxDurationMs: 900_000, limitReached: false, limitReason: null, lastCompletedSessionId: null
    } });
    await waitFor(() => expect(screen.getByLabelText("Elapsed time")).toHaveTextContent("01:01"));
    expect(screen.getByRole("meter", { name: "Microphone input level" })).toHaveAttribute("value", "61");
    expect(screen.getByText("15:00 max")).toBeVisible();
  });

  it("restores a saved recording limit and keeps the active session's limit when it changes", async () => {
    const user = userEvent.setup();
    let stored = toStoredAppSettings(createDefaultAppSettings());
    settingsMocks.loadAppSettings.mockImplementation(async () => normalizeStoredAppSettings(stored));
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => {
      stored = toStoredAppSettings(settings);
      return normalizeStoredAppSettings(stored);
    });
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    recordingMocks.startRecording.mockImplementation(async () => ({
      id: "session-1",
      inputDeviceName: "USB Mic",
      maxDurationMs: stored.recording_limit_minutes * 60_000
    }));

    const openLimit = async () => {
      await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
      await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "recording limit{Enter}");
      return screen.getByRole("button", { name: "Recording limit" });
    };
    const page = render(Page);
    const initialLimit = await openLimit();
    expect(initialLimit).toHaveFocus();
    expect(initialLimit).toHaveAccessibleDescription("15 minutes");
    await chooseMenuOption(user, "Recording limit", "30 minutes");
    await waitFor(() => expect(stored.recording_limit_minutes).toBe(30));

    page.unmount();
    render(Page);
    expect(await openLimit()).toHaveAccessibleDescription("30 minutes");
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    expect(await screen.findByText("30:00 max")).toBeVisible();

    await openLimit();
    await chooseMenuOption(user, "Recording limit", "5 minutes");
    await waitFor(() => expect(stored.recording_limit_minutes).toBe(5));
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    expect(screen.getByText("30:00 max")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Discard recording" }));
    const next = await screen.findByRole("button", { name: "Start recording" });
    recordingMocks.startRecording.mockResolvedValueOnce({
      id: "session-2", inputDeviceName: "USB Mic", maxDurationMs: stored.recording_limit_minutes * 60_000
    });
    await user.click(next);
    expect(await screen.findByText("05:00 max")).toBeVisible();
  });

  it("keeps audio available for transcription when the file size limit stops recording early", async () => {
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    const maxDurationMs = 60 * 60_000;
    const elapsedMs = 23 * 60_000;
    const audio = createStoppedRecording("size-limited");
    recordingMocks.getCompletedRecording.mockResolvedValueOnce({
      ...audio,
      audioInput: { ...audio.audioInput, durationMs: elapsedMs },
      maxDurationMs,
      limitReached: true,
      limitReason: "fileSize"
    });
    render(Page);
    await waitFor(() => expect(recordingMocks.getRecordingStatus).toHaveBeenCalled());
    publishRecordingUpdate({ kind: "status", value: {
      phase: "idle", activeSessionId: null, inputDeviceName: null, elapsedMs, inputPeak: null,
      remainingMs: 0, maxDurationMs, limitReached: true, limitReason: "fileSize",
      lastCompletedSessionId: "size-limited"
    } });

    expect(await screen.findByText("Recording stopped at the file size limit. The audio is ready to transcribe."))
      .toBeVisible();
    expect(await screen.findByRole("button", { name: "Transcribe with Local Whisper" })).toBeEnabled();
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();
  });

  it.each(["openai", null])("uses only Local Whisper with a saved provider choice of %s", async (provider) => {
    const user = userEvent.setup();
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings(), provider, whisperModel: "tiny-q5_1"
    });
    render(Page);

    expect(await screen.findByRole("button", { name: "Install Whisper Tiny" })).toBeVisible();
    expect(settingsMocks.getTranscriptionProviderReadiness).toHaveBeenCalledWith("local-whisper", "tiny-q5_1");
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Transcription settings for Local Whisper" }));
    const settings = screen.getByRole("region", { name: "Transcription" });
    expect(within(settings).getByRole("button", { name: "Model" })).toHaveAccessibleDescription("Whisper Tiny");
    expect(within(settings).queryByRole("button", { name: "Provider" })).not.toBeInTheDocument();
    expect(within(settings).queryByLabelText(/API key/i)).not.toBeInTheDocument();
    await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "OpenAI");
    expect(await screen.findByText("No matching settings.")).toBeVisible();
  });


  it("lets an active recording stop locally after selecting an uninstalled model", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockImplementation(async (_provider, model) =>
      model === "tiny-q5_1" ? "missingLocalModel" : "ready"
    );
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" });
    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    await chooseMenuOption(user, "Model", "Whisper Tiny");
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));

    expect(await screen.findByText("Recorded audio")).toBeTruthy();
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();
  });

  it("shows a recording completed through a native shortcut without running final transcription", async () => {
    recordingMocks.getRecordingStatus.mockResolvedValue({
      phase: "idle",
      activeSessionId: null,
      inputDeviceName: null,
      elapsedMs: null,
    inputPeak: null,
      remainingMs: null,
      maxDurationMs: 900_000,
      limitReached: false,
      limitReason: null,
      lastCompletedSessionId: "shortcut-session"
    });
    render(Page);

    expect(await screen.findByText("Recorded audio")).toBeTruthy();
    expect(recordingMocks.getCompletedRecording).toHaveBeenCalledWith("shortcut-session");
    expect(recordingMocks.stopRecording).not.toHaveBeenCalled();
    expect(transcriptionMocks.getCompletedTranscriptionStatus).toHaveBeenCalledWith("shortcut-session");
    expect(transcriptionMocks.runCompletedRecordingTranscription).not.toHaveBeenCalled();
  });

  it("keeps the live text visible through finalization and then edits the same field", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    let finish = () => {};
    transcriptionMocks.runCompletedRecordingTranscription.mockImplementationOnce(() => new Promise((resolve) => {
      finish = () => resolve(createTranscriptionResult());
    }));
    render(Page);

    const field = screen.getByRole("textbox", { name: "Transcript" });
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    const stop = await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" });
    publishRecordingUpdate({ kind: "livePreview", value: {
      sessionId: "session-1", update: { kind: "draft", stable: "Words", tail: " in progress." }
    } });
    await waitFor(() => expect(field).toHaveValue("Words in progress."));
    await user.click(stop);
    expect(await screen.findByText("Transcribing", { selector: "h2" })).toBeVisible();
    expect(field).toHaveValue("Words in progress.");
    expect(field).toHaveAttribute("readonly");
    await waitFor(() => expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledWith(
      "session-1", { kind: "transcribe", expectedProvider: "local-whisper" }
    ));
    finish();
    await waitFor(() => expect(field).not.toHaveAttribute("readonly"));
    expect(screen.getByRole("textbox", { name: "Transcript" })).toBe(field);
    expect(field).toHaveValue("Transcript ready");
    await user.type(field, " to edit.");
    expect(field).toHaveValue("Transcript ready to edit.");
  });

  it("starts a fresh transcript when a native shortcut starts the next recording", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const field = screen.getByRole("textbox", { name: "Transcript" });
    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" }));
    await waitFor(() => expect(field).toHaveValue("Transcript ready"));

    publishRecordingUpdate({ kind: "status", value: {
      phase: "recording", activeSessionId: "shortcut-session", inputDeviceName: "USB Mic",
      elapsedMs: 800, inputPeak: 1000, remainingMs: 899_200, maxDurationMs: 900_000,
      limitReached: false, limitReason: null, lastCompletedSessionId: null
    } });
    publishRecordingUpdate({ kind: "livePreview", value: {
      sessionId: "shortcut-session", update: { kind: "draft", stable: "", tail: "New speech." }
    } });
    await waitFor(() => expect(field).toHaveValue("New speech."));
    expect(field).toHaveAttribute("readonly");
    recordingMocks.stopRecording.mockResolvedValueOnce(createStoppedRecording("shortcut-session"));
    let finish = () => {};
    transcriptionMocks.runCompletedRecordingTranscription.mockImplementationOnce(() => new Promise((resolve) => {
      finish = () => resolve(createTranscriptionResult());
    }));
    await user.click(screen.getByRole("button", { name: "Stop and transcribe with Local Whisper" }));
    await waitFor(() => expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenCalledWith(
      "shortcut-session", { kind: "transcribe", expectedProvider: "local-whisper" }
    ));
    expect(field).toHaveValue("New speech.");
    finish();
    await waitFor(() => expect(field).not.toHaveAttribute("readonly"));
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

    await user.click(screen.getByRole("button", { name: "Transcription settings for Local Whisper" }));
    expect(screen.queryByLabelText(/API key/iu)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Model" })).toHaveAccessibleDescription("Whisper Base");
    await chooseMenuOption(user, "Model", "Whisper Tiny");
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    await user.click(await screen.findByRole("button", { name: "Install Whisper Tiny" }));
    expect(await screen.findByRole("heading", { name: "Installing Whisper Tiny" })).toBeVisible();
    expect(screen.getByRole<HTMLProgressElement>("progressbar", { name: "Whisper model download" }).value).toBe(50);
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();

    await user.click(workspaceNavigation().getByRole("button", { name: "Settings" }));
    expect(screen.getByRole("button", { name: "Model" })).toBeDisabled();
    expect(screen.getByText("Downloading model…")).toBeVisible();
    expect(screen.getByRole("progressbar", { name: "Whisper model download" })).toHaveValue(50);
    await user.click(workspaceNavigation().getByRole("button", { name: "Recorder" }));
    expect(screen.getByRole("heading", { name: "Installing Whisper Tiny" })).toBeVisible();
    failDownload("The model download could not be completed.");

    expect(await screen.findByText("The model download could not be completed.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Start recording" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Install Whisper Tiny" }));

    const readyStart = await screen.findByRole("button", { name: "Start recording" });
    expect(settingsMocks.getTranscriptionProviderReadiness).toHaveBeenLastCalledWith("local-whisper", "tiny-q5_1");
    await waitFor(() => expect(readyStart).toBeEnabled());
    await user.click(readyStart);
    expect(recordingMocks.startRecording).toHaveBeenCalledTimes(1);
  });

  it("shows local save warnings and offers retry alongside the transcript", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    transcriptionMocks.runCompletedRecordingTranscription.mockResolvedValueOnce({
      transcript: { text: "Recovered text", provider: "local-whisper", model: "base-q5_1", language: null, durationMs: 42_000 },
      remoteCleanupError: null,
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
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" }));

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Recovered text");
    expect(screen.getByRole("status", { name: "Transcription warnings" })).toHaveTextContent("Could not save transcription history.");
    const retry = screen.getByRole("button", { name: "Retry local save" });
    transcriptionMocks.getCompletedTranscriptionStatus.mockResolvedValueOnce({
      attemptedProvider: "local-whisper", hasAudio: true, hasResult: true, canRetryLocalSteps: true
    });
    await user.click(retry);

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");
    expect(transcriptionMocks.runCompletedRecordingTranscription).toHaveBeenNthCalledWith(2, "session-1", { kind: "retryLocal" });
  });

  it("copies the edited transcript and keeps the draft if the next recording fails to start", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");
    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);
    await user.click(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" }));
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
    expect(await screen.findByRole("button", { name: "Stop and transcribe with Local Whisper" })).toBeVisible();
    expect(screen.getByRole("textbox", { name: "Transcript" })).toHaveValue("");
  });

  it("shows the detected language inside the auto-detect option label", async () => {
    const user = userEvent.setup();
    settingsMocks.getTranscriptionProviderReadiness.mockResolvedValue("ready");

    render(Page);

    const start = await screen.findByRole("button", { name: "Start recording" });
    await waitFor(() => expect(start).toBeEnabled());
    await user.click(start);

    await waitFor(() => {
      expect(recordingMocks.startRecording).toHaveBeenCalledWith(true);
    });

    await user.click(screen.getByRole("button", { name: "Stop and transcribe with Local Whisper" }));

    await waitFor(() => {
      expect(recordingMocks.stopRecording).toHaveBeenCalledTimes(1);
    });

    expect(await screen.findByRole("textbox", { name: "Transcript" })).toHaveValue("Transcript ready");

    await user.click(screen.getAllByRole("button", { name: "Settings" })[0]);

    expect(await screen.findByText("Auto-detect (English)")).toBeTruthy();
  });

  it("refreshes an open History view when a shortcut transcript is saved", async () => {
    const user = userEvent.setup();
    const entry = createHistorySummary("shortcut-1", "Dictated with the shortcut");
    let finishInitialHistoryLoad!: (entries: typeof entry[]) => void;
    historyMocks.getHistory.mockImplementationOnce(() => new Promise((resolve) => {
      finishInitialHistoryLoad = resolve;
    })).mockResolvedValue([entry]);
    historyMocks.getTranscription.mockResolvedValue(createHistoryEntry(entry.id, entry.text));
    render(Page);

    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));
    expect(await screen.findByText("Loading history...")).toBeVisible();
    publishRecordingUpdate({ kind: "historyChanged" });
    expect(await screen.findByRole("button", { name: /^Dictated with the shortcut/ })).toBeVisible();

    finishInitialHistoryLoad([]);
    await tick();
    expect(historyMocks.getHistory).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: /^Dictated with the shortcut/ })).toBeVisible();
  });

  it("shows a failed shortcut history save with a way back to Recorder", async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(workspaceNavigation().getByRole("button", { name: "History" }));

    publishRecordingUpdate({
      kind: "shortcutHistoryWarning",
      value: {
        sessionId: "shortcut-1",
        title: "Could not save transcript to History",
        body: "Your transcript is on the clipboard. Open Recorder and choose Retry local save."
      }
    });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Could not save transcript to History");
    expect(alert).toHaveTextContent("Your transcript is on the clipboard");
    expect(alert).toHaveTextContent("Retry local save");

    await user.click(screen.getByRole("button", { name: "Open Recorder" }));
    expect(await screen.findByRole("heading", { name: "Recorder" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("manages Settings for Whisper language, audio retention, and shortcuts", async () => {
    const user = userEvent.setup();
    const persistedSettings = {
      ...createDefaultAppSettings(),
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

    await chooseMenuOption(user, "Language", "Japanese");
    const updatedSettings = { ...persistedSettings, whisperLanguage: "ja" };
    await waitFor(() => expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith(updatedSettings));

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

    await user.click(screen.getByRole("radio", { name: "Clipboard only" }));

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        shortcut: "CommandOrControl+Alt+R",
        externalTranscriptDelivery: "clipboard"
      });
    });
    expect(screen.getByRole("radio", { name: "Clipboard only" })).toBeChecked();

    await user.click(settingsNavigation().getByRole("button", { name: "Preferences" }));
    const saveAudio = screen.getByRole("switch", { name: "Save audio files" });
    await user.click(saveAudio);
    expect(saveAudio).toBeChecked();

    await waitFor(() => {
      expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
        ...updatedSettings,
        saveAudioFiles: true,
        shortcut: "CommandOrControl+Alt+R",
        externalTranscriptDelivery: "clipboard"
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
        externalTranscriptDelivery: "clipboard",
        shortcut: null
      });
    });
    expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith(null);
  });
});
