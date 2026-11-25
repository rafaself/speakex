import { beforeEach, describe, expect, it, vi } from "vitest";

import { createDefaultAppSettings } from "$lib/settings/schema";
import type { RecordingShortcutStatus } from "$lib/native/shortcut";

const shortcutMocks = vi.hoisted(() => ({
  applyRecordingShortcut: vi.fn(),
  getRecordingShortcutStatus: vi.fn()
}));

const secretStoreMocks = vi.hoisted(() => ({
  clearProviderApiKey: vi.fn(),
  saveProviderApiKey: vi.fn()
}));

const settingsMocks = vi.hoisted(() => ({
  getTranscriptionProviderReadiness: vi.fn(),
  loadAppSettings: vi.fn(),
  saveAppSettings: vi.fn()
}));

vi.mock("$lib/native/shortcut", () => ({
  applyRecordingShortcut: shortcutMocks.applyRecordingShortcut,
  getRecordingShortcutStatus: shortcutMocks.getRecordingShortcutStatus
}));

vi.mock("$lib/native/secret-store", () => ({
  clearProviderApiKey: secretStoreMocks.clearProviderApiKey,
  saveProviderApiKey: secretStoreMocks.saveProviderApiKey
}));

vi.mock("$lib/native/settings", () => ({
  getTranscriptionProviderReadiness: settingsMocks.getTranscriptionProviderReadiness,
  loadAppSettings: settingsMocks.loadAppSettings,
  saveAppSettings: settingsMocks.saveAppSettings
}));

import { createSettingsController } from "./controller";

function createControllerHarness() {
  const state = {
    settingsDraft: createDefaultAppSettings(),
    settingsState: "idle" as "idle" | "loading" | "saving" | "error",
    settingsError: "",
    availableRecordingDevices: [{ name: "USB Mic", label: "USB Mic", isDefault: true }],
    recordingInputOptionsArgs: null as {
      devices: Array<{ name: string; label: string; isDefault: boolean }>;
      selectedMicrophone: string;
    } | null,
    providerApiKeyDraft: "",
    providerReady: false,
    providerReadinessState: "missing" as "loading" | "present" | "missing" | "error",
    providerSetupActionState: "idle" as "idle" | "checking" | "saving" | "clearing" | "error",
    providerSetupStatusDetail: "",
    recordingShortcutDraft: "",
    recordingShortcutStatus: null as RecordingShortcutStatus | null,
    recordingShortcutActionState: "idle" as
      | "idle"
      | "loading"
      | "applying"
      | "reapplying"
      | "clearing"
      | "error",
    recordingShortcutError: "",
    canClearRecordingShortcut: true,
    idleStatusSyncs: 0
  };

  const controller = createSettingsController({
    getSettingsDraft: () => state.settingsDraft,
    patchSettingsDraft: (value) => {
      state.settingsDraft = { ...state.settingsDraft, ...value };
    },
    setSettingsState: (value) => {
      state.settingsState = value;
    },
    setSettingsError: (value) => {
      state.settingsError = value;
    },
    getAvailableRecordingDevices: () => state.availableRecordingDevices,
    setRecordingInputOptions: (devices, selectedMicrophone) => {
      state.recordingInputOptionsArgs = { devices, selectedMicrophone };
    },
    getActiveRecordingSession: () => false,
    getAppStatusPhase: () => "idle",
    syncIdleStatus: () => {
      state.idleStatusSyncs += 1;
    },
    getProviderApiKeyDraft: () => state.providerApiKeyDraft,
    setProviderApiKeyDraft: (value) => {
      state.providerApiKeyDraft = value;
    },
    getProviderReady: () => state.providerReady,
    setProviderReady: (value) => {
      state.providerReady = value;
    },
    setProviderReadinessState: (value) => {
      state.providerReadinessState = value;
    },
    setProviderSetupActionState: (value) => {
      state.providerSetupActionState = value;
    },
    getProviderSetupActionState: () => state.providerSetupActionState,
    setProviderSetupStatusDetail: (value) => {
      state.providerSetupStatusDetail = value;
    },
    setWhisperModelDownload: vi.fn(),
    getRecordingShortcutDraft: () => state.recordingShortcutDraft,
    setRecordingShortcutDraft: (value) => {
      state.recordingShortcutDraft = value;
    },
    setRecordingShortcutStatus: (value) => {
      state.recordingShortcutStatus = value;
    },
    getRecordingShortcutActionState: () => state.recordingShortcutActionState,
    setRecordingShortcutActionState: (value) => {
      state.recordingShortcutActionState = value;
    },
    setRecordingShortcutError: (value) => {
      state.recordingShortcutError = value;
    },
    canClearRecordingShortcut: () => state.canClearRecordingShortcut,
    reportErrorLog: vi.fn().mockResolvedValue(undefined)
  });

  return { controller, state };
}

describe("createSettingsController", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("hydrates the draft from persisted settings", async () => {
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings(),
      defaultLanguage: "pt-BR",
      shortcut: "CommandOrControl+Alt+A"
    });

    const { controller, state } = createControllerHarness();

    await controller.hydrateSettings();

    expect(state.settingsDraft.defaultLanguage).toBe("pt-BR");
    expect(state.recordingShortcutDraft).toBe("CommandOrControl+Alt+A");
    expect(state.settingsState).toBe("idle");
  });

  it("persists settings and refreshes input options with the saved microphone", async () => {
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);

    const { controller, state } = createControllerHarness();

    await controller.persistSettings({
      ...state.settingsDraft,
      selectedMicrophone: "USB Mic",
      defaultLanguage: "pt-BR"
    });

    expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
      ...createDefaultAppSettings(),
      selectedMicrophone: "USB Mic",
      defaultLanguage: "pt-BR"
    });
    expect(state.recordingInputOptionsArgs).toEqual({
      devices: [{ name: "USB Mic", label: "USB Mic", isDefault: true }],
      selectedMicrophone: "USB Mic"
    });
    expect(state.idleStatusSyncs).toBe(1);
    expect(state.settingsState).toBe("idle");
  });

  it("restores the last saved settings when persistence fails", async () => {
    settingsMocks.loadAppSettings.mockResolvedValue({
      ...createDefaultAppSettings(),
      selectedMicrophone: "USB Mic"
    });

    const { controller, state } = createControllerHarness();
    await controller.hydrateSettings();

    settingsMocks.saveAppSettings.mockRejectedValue(new Error("Save failed"));

    await expect(
      controller.persistSettings(
        {
          ...state.settingsDraft,
          defaultLanguage: "pt-BR"
        },
        { rethrow: true }
      )
    ).rejects.toThrow("Save failed");

    expect(state.settingsDraft.defaultLanguage).toBe("auto");
    expect(state.settingsError).toBe("Save failed");
    expect(state.settingsState).toBe("error");
  });

  it("saves a Gemini API key and updates the local status", async () => {
    secretStoreMocks.saveProviderApiKey.mockResolvedValue(undefined);

    const { controller, state } = createControllerHarness();
    state.settingsDraft.provider = "gemini";
    state.providerApiKeyDraft = "api-key-123";

    await controller.submitProviderApiKey();

    expect(secretStoreMocks.saveProviderApiKey).toHaveBeenCalledWith("gemini", "api-key-123");
    expect(state.providerApiKeyDraft).toBe("");
    expect(state.providerReady).toBe(true);
    expect(state.providerReadinessState).toBe("present");
    expect(state.providerSetupStatusDetail).toBe("");
  });

  it("summarizes secure storage failures when saving the Gemini API key", async () => {
    secretStoreMocks.saveProviderApiKey.mockRejectedValue(new Error("secure storage is unavailable"));

    const { controller, state } = createControllerHarness();
    state.settingsDraft.provider = "gemini";
    state.providerApiKeyDraft = "api-key-123";

    await controller.submitProviderApiKey();

    expect(state.providerSetupActionState).toBe("error");
    expect(state.providerSetupStatusDetail).toBe(
      "Secure storage is unavailable, so SpeakEx could not save the API key."
    );
  });

  it("clears the draft and ignores an older keychain result after selecting another provider", async () => {
    let resolveFirstCheck: (present: string) => void = () => undefined;
    const pending = new Promise<string>((resolve) => {
      resolveFirstCheck = resolve;
    });
    settingsMocks.getTranscriptionProviderReadiness
      .mockReturnValueOnce(pending)
      .mockResolvedValueOnce("missingApiKey");
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);
    const { controller, state } = createControllerHarness();
    state.settingsDraft.provider = "gemini";

    const firstCheck = controller.refreshProviderReadiness();
    state.providerApiKeyDraft = "unsaved-gemini-key";
    controller.updateProvider("openai");
    resolveFirstCheck("ready");
    await firstCheck;

    expect(state.settingsDraft.provider).toBe("openai");
    expect(state.providerApiKeyDraft).toBe("");
    expect(state.providerReady).toBe(false);
    expect(state.providerReadinessState).toBe("missing");
    expect(settingsMocks.getTranscriptionProviderReadiness.mock.calls).toEqual([["gemini", null], ["openai", null]]);
  });

  it("ignores readiness for an older Whisper model selection", async () => {
    let finishFirstCheck: (status: string) => void = () => {};
    const pending = new Promise<string>((resolve) => { finishFirstCheck = resolve; });
    settingsMocks.getTranscriptionProviderReadiness
      .mockReturnValueOnce(pending)
      .mockResolvedValueOnce("missingLocalModel");
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);
    const { controller, state } = createControllerHarness();
    state.settingsDraft = {
      ...state.settingsDraft, provider: "local-whisper", whisperModel: "tiny-q5_1"
    };

    const firstCheck = controller.refreshProviderReadiness();
    controller.updateWhisperModel("base-q5_1");
    finishFirstCheck("ready");
    await firstCheck;

    expect(state.settingsDraft.whisperModel).toBe("base-q5_1");
    expect(state.providerReady).toBe(false);
    expect(state.providerReadinessState).toBe("missing");
    expect(settingsMocks.getTranscriptionProviderReadiness.mock.calls).toEqual([
      ["local-whisper", "tiny-q5_1"], ["local-whisper", "base-q5_1"]
    ]);
  });

  it("saves and applies the recording shortcut", async () => {
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);
    shortcutMocks.applyRecordingShortcut.mockResolvedValue({
      state: "active",
      source: "saved",
      requestedShortcut: "CommandOrControl+Alt+A",
      activeShortcut: "CommandOrControl+Alt+A",
      detail: null
    });

    const { controller, state } = createControllerHarness();
    state.recordingShortcutDraft = " CommandOrControl+Alt+A ";

    await controller.submitRecordingShortcut();

    expect(settingsMocks.saveAppSettings).toHaveBeenCalledWith({
      ...createDefaultAppSettings(),
      shortcut: "CommandOrControl+Alt+A"
    });
    expect(shortcutMocks.applyRecordingShortcut).toHaveBeenCalledWith("CommandOrControl+Alt+A");
    expect(state.recordingShortcutDraft).toBe("CommandOrControl+Alt+A");
    expect(state.recordingShortcutStatus).toMatchObject({
      state: "active",
      activeShortcut: "CommandOrControl+Alt+A"
    });
    expect(state.recordingShortcutActionState).toBe("idle");
  });
});
