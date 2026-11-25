import { beforeEach, describe, expect, it, vi } from "vitest";

import { createDefaultAppSettings } from "$lib/settings/schema";
import type { RecordingShortcutStatus } from "$lib/native/shortcut";

const shortcutMocks = vi.hoisted(() => ({
  applyRecordingShortcut: vi.fn(),
  getRecordingShortcutStatus: vi.fn()
}));

const secretStoreMocks = vi.hoisted(() => ({
  clearProviderApiKey: vi.fn(),
  hasProviderApiKey: vi.fn(),
  saveProviderApiKey: vi.fn()
}));

const settingsMocks = vi.hoisted(() => ({
  loadAppSettings: vi.fn(),
  saveAppSettings: vi.fn()
}));

vi.mock("$lib/native/shortcut", () => ({
  applyRecordingShortcut: shortcutMocks.applyRecordingShortcut,
  getRecordingShortcutStatus: shortcutMocks.getRecordingShortcutStatus
}));

vi.mock("$lib/native/secret-store", () => ({
  clearProviderApiKey: secretStoreMocks.clearProviderApiKey,
  hasProviderApiKey: secretStoreMocks.hasProviderApiKey,
  saveProviderApiKey: secretStoreMocks.saveProviderApiKey
}));

vi.mock("$lib/native/settings", () => ({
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
    providerApiKeyPresence: false,
    providerApiKeyPresenceState: "missing" as "loading" | "present" | "missing" | "error",
    providerApiKeyActionState: "idle" as "idle" | "checking" | "saving" | "clearing" | "error",
    providerApiKeyStatusDetail: "",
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
    getProviderApiKeyPresence: () => state.providerApiKeyPresence,
    setProviderApiKeyPresence: (value) => {
      state.providerApiKeyPresence = value;
    },
    setProviderApiKeyPresenceState: (value) => {
      state.providerApiKeyPresenceState = value;
    },
    setProviderApiKeyActionState: (value) => {
      state.providerApiKeyActionState = value;
    },
    getProviderApiKeyActionState: () => state.providerApiKeyActionState,
    setProviderApiKeyStatusDetail: (value) => {
      state.providerApiKeyStatusDetail = value;
    },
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
    expect(state.providerApiKeyPresence).toBe(true);
    expect(state.providerApiKeyPresenceState).toBe("present");
    expect(state.providerApiKeyStatusDetail).toBe("");
  });

  it("summarizes secure storage failures when saving the Gemini API key", async () => {
    secretStoreMocks.saveProviderApiKey.mockRejectedValue(new Error("secure storage is unavailable"));

    const { controller, state } = createControllerHarness();
    state.settingsDraft.provider = "gemini";
    state.providerApiKeyDraft = "api-key-123";

    await controller.submitProviderApiKey();

    expect(state.providerApiKeyActionState).toBe("error");
    expect(state.providerApiKeyStatusDetail).toBe(
      "Secure storage is unavailable, so SpeakEx could not save the API key."
    );
  });

  it("clears the draft and ignores an older keychain result after selecting another provider", async () => {
    let resolveFirstCheck: (present: boolean) => void = () => undefined;
    const pending = new Promise<boolean>((resolve) => {
      resolveFirstCheck = resolve;
    });
    secretStoreMocks.hasProviderApiKey
      .mockReturnValueOnce(pending)
      .mockResolvedValueOnce(false);
    settingsMocks.saveAppSettings.mockImplementation(async (settings) => settings);
    const { controller, state } = createControllerHarness();
    state.settingsDraft.provider = "gemini";

    const firstCheck = controller.refreshProviderApiKeyPresence();
    state.providerApiKeyDraft = "unsaved-gemini-key";
    controller.updateProvider("openai");
    resolveFirstCheck(true);
    await firstCheck;

    expect(state.settingsDraft.provider).toBe("openai");
    expect(state.providerApiKeyDraft).toBe("");
    expect(state.providerApiKeyPresence).toBe(false);
    expect(state.providerApiKeyPresenceState).toBe("missing");
    expect(secretStoreMocks.hasProviderApiKey.mock.calls).toEqual([["gemini"], ["openai"]]);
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
