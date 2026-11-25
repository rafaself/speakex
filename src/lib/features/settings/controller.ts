import {
  applyRecordingShortcut,
  getRecordingShortcutStatus,
  type RecordingShortcutStatus
} from "$lib/native/shortcut";
import {
  clearProviderApiKey,
  hasProviderApiKey,
  saveProviderApiKey
} from "$lib/native/secret-store";
import { loadAppSettings, saveAppSettings } from "$lib/native/settings";
import { type DraftToggleKey } from "$lib/stores/app-shell";
import type {
  ProviderApiKeyActionState,
  ProviderApiKeyPresenceState,
  ProviderId,
  SettingsDraft
} from "$lib/types/app-shell";
import type { RecordingInputDevice } from "$lib/native/recording";

interface SettingsControllerContext {
  getSettingsDraft: () => SettingsDraft;
  patchSettingsDraft: (value: Partial<SettingsDraft>) => void;
  setSettingsState: (state: "idle" | "loading" | "saving" | "error") => void;
  setSettingsError: (message: string) => void;
  getAvailableRecordingDevices: () => RecordingInputDevice[];
  setRecordingInputOptions: (devices: RecordingInputDevice[], selectedMicrophone: string) => void;
  getActiveRecordingSession: () => boolean;
  getAppStatusPhase: () => string;
  syncIdleStatus: () => void;
  getProviderApiKeyDraft: () => string;
  setProviderApiKeyDraft: (value: string) => void;
  getProviderApiKeyPresence: () => boolean;
  setProviderApiKeyPresence: (value: boolean) => void;
  setProviderApiKeyPresenceState: (value: ProviderApiKeyPresenceState) => void;
  setProviderApiKeyActionState: (value: ProviderApiKeyActionState) => void;
  getProviderApiKeyActionState: () => ProviderApiKeyActionState;
  setProviderApiKeyStatusDetail: (value: string) => void;
  getRecordingShortcutDraft: () => string;
  setRecordingShortcutDraft: (value: string) => void;
  setRecordingShortcutStatus: (value: RecordingShortcutStatus | null) => void;
  getRecordingShortcutActionState: () => "idle" | "loading" | "applying" | "reapplying" | "clearing" | "error";
  setRecordingShortcutActionState: (
    value: "idle" | "loading" | "applying" | "reapplying" | "clearing" | "error"
  ) => void;
  setRecordingShortcutError: (value: string) => void;
  canClearRecordingShortcut: () => boolean;
  reportErrorLog: (entry: { scope: string; summary: string; detail: string }) => Promise<void>;
}

function summarizeProviderApiKeyFailure(detail: string, action: "check" | "save" | "clear") {
  if (/^secure storage is unavailable$/iu.test(detail.trim())) {
    return `Secure storage is unavailable, so SpeakEx could not ${action} the API key.`;
  }

  return `SpeakEx could not ${action} the API key in the OS keychain.`;
}

export function createSettingsController(context: SettingsControllerContext) {
  let lastSavedSettings: SettingsDraft | null = null;
  let settingsSaveQueue = Promise.resolve();
  let latestSettingsRequest = 0;
  let latestKeyCheck = 0;

  function reportSettingsError(summary: string, detail: string) {
    void context.reportErrorLog({
      scope: "settings",
      summary,
      detail
    });
  }

  async function hydrateSettings() {
    context.setSettingsState("loading");
    context.setSettingsError("");

    try {
      const persistedSettings = await loadAppSettings();

      context.patchSettingsDraft(persistedSettings);
      lastSavedSettings = persistedSettings;
      context.setRecordingShortcutDraft(persistedSettings.shortcut ?? "");
      context.setSettingsState("idle");
    } catch (error) {
      const detail = error instanceof Error ? error.message : "Unable to load saved preferences";
      context.setSettingsError(detail);
      context.setSettingsState("error");
      reportSettingsError("Saved preferences could not be loaded.", detail);
    }
  }

  async function persistSettings(
    nextSettings: SettingsDraft,
    options: { rethrow?: boolean } = {}
  ) {
    const requestId = ++latestSettingsRequest;

    context.patchSettingsDraft(nextSettings);
    context.setSettingsState("saving");
    context.setSettingsError("");

    const saveOperation = settingsSaveQueue
      .catch(() => undefined)
      .then(() => saveAppSettings(nextSettings));

    settingsSaveQueue = saveOperation.then(
      () => undefined,
      () => undefined
    );

    try {
      const persistedSettings = await saveOperation;

      lastSavedSettings = persistedSettings;

      if (requestId !== latestSettingsRequest) {
        return;
      }

      context.patchSettingsDraft(persistedSettings);
      context.setRecordingInputOptions(
        context.getAvailableRecordingDevices(),
        persistedSettings.selectedMicrophone
      );

      if (!context.getActiveRecordingSession() && context.getAppStatusPhase() === "idle") {
        context.syncIdleStatus();
      }

      context.setSettingsState("idle");
    } catch (error) {
      const resolvedError =
        error instanceof Error ? error : new Error("Unable to save preferences");

      if (requestId !== latestSettingsRequest) {
        if (options.rethrow) {
          throw resolvedError;
        }

        return;
      }

      context.setSettingsError(resolvedError.message);
      context.setSettingsState("error");
      reportSettingsError("Preferences could not be saved.", resolvedError.message);

      if (lastSavedSettings) {
        const providerChanged = context.getSettingsDraft().provider !== lastSavedSettings.provider;
        context.patchSettingsDraft(lastSavedSettings);
        if (providerChanged) {
          await refreshProviderApiKeyPresence();
        }
        context.setRecordingInputOptions(
          context.getAvailableRecordingDevices(),
          lastSavedSettings.selectedMicrophone
        );
      }

      if (options.rethrow) {
        throw resolvedError;
      }
    }
  }

  async function refreshRecordingShortcutStatus(showFeedback = true) {
    if (
      context.getRecordingShortcutActionState() === "applying" ||
      context.getRecordingShortcutActionState() === "reapplying" ||
      context.getRecordingShortcutActionState() === "clearing"
    ) {
      return;
    }

    context.setRecordingShortcutActionState("loading");

    if (showFeedback) {
      context.setRecordingShortcutError("");
    }

    try {
      context.setRecordingShortcutStatus(await getRecordingShortcutStatus());
      context.setRecordingShortcutActionState("idle");
    } catch (error) {
      const detail =
        error instanceof Error ? error.message : "Unable to load the recording shortcut status.";
      context.setRecordingShortcutActionState("error");
      context.setRecordingShortcutError(detail);
      reportSettingsError("Recording shortcut status could not be loaded.", detail);
    }
  }

  async function refreshProviderApiKeyPresence() {
    const provider = context.getSettingsDraft().provider;
    const check = ++latestKeyCheck;
    context.setProviderApiKeyDraft("");
    context.setProviderApiKeyPresence(false);
    context.setProviderApiKeyStatusDetail("");

    if (provider === null) {
      context.setProviderApiKeyActionState("idle");
      context.setProviderApiKeyPresenceState("missing");
      return;
    }

    context.setProviderApiKeyActionState("checking");
    context.setProviderApiKeyPresenceState("loading");

    try {
      const present = await hasProviderApiKey(provider);
      if (check === latestKeyCheck && context.getSettingsDraft().provider === provider) {
        context.setProviderApiKeyPresence(present);
        context.setProviderApiKeyPresenceState(present ? "present" : "missing");
        context.setProviderApiKeyActionState("idle");
      }
    } catch (error) {
      if (check === latestKeyCheck && context.getSettingsDraft().provider === provider) {
        const detail = summarizeProviderApiKeyFailure(readKeyError(error), "check");
        context.setProviderApiKeyPresenceState("error");
        context.setProviderApiKeyActionState("error");
        context.setProviderApiKeyStatusDetail(detail);
        reportSettingsError("API key status could not be checked.", detail);
      }
    }
  }

  function readKeyError(error: unknown): string {
    return typeof error === "string" ? error : error instanceof Error ? error.message : "";
  }

  function updateProvider(provider: ProviderId | null) {
    const settings = context.getSettingsDraft();
    const action = context.getProviderApiKeyActionState();
    if (settings.provider === provider || action === "saving" || action === "clearing") {
      return;
    }

    void persistSettings({ ...settings, provider });
    void refreshProviderApiKeyPresence();
  }

  function updateOpenRouterModel(model: string) {
    void persistSettings({
      ...context.getSettingsDraft(),
      openRouterModel: model
    });
  }

  function updateLanguage(defaultLanguage: string) {
    void persistSettings({
      ...context.getSettingsDraft(),
      defaultLanguage
    });
  }

  function updateMicrophone(selectedMicrophone: string) {
    context.setRecordingInputOptions(context.getAvailableRecordingDevices(), selectedMicrophone);

    void persistSettings({
      ...context.getSettingsDraft(),
      selectedMicrophone
    });
  }

  function toggleSetting(key: DraftToggleKey) {
    const draft = context.getSettingsDraft();

    void persistSettings({
      ...draft,
      [key]: !draft[key]
    });
  }

  async function saveAndApplyRecordingShortcut(
    shortcut: string | null,
    action: "applying" | "clearing"
  ) {
    context.setRecordingShortcutActionState(action);
    context.setRecordingShortcutError("");

    try {
      await persistSettings(
        {
          ...context.getSettingsDraft(),
          shortcut
        },
        { rethrow: true }
      );

      const savedShortcut = context.getSettingsDraft().shortcut;
      context.setRecordingShortcutDraft(savedShortcut ?? "");
      context.setRecordingShortcutStatus(await applyRecordingShortcut(savedShortcut));
      context.setRecordingShortcutActionState("idle");
    } catch (error) {
      const detail =
        error instanceof Error
          ? error.message
          : action === "clearing"
            ? "Unable to clear the saved recording shortcut."
            : "Unable to save and apply the recording shortcut.";
      context.setRecordingShortcutDraft(context.getSettingsDraft().shortcut ?? "");
      context.setRecordingShortcutActionState("error");
      context.setRecordingShortcutError(detail);
      reportSettingsError(
        action === "clearing"
          ? "Recording shortcut could not be cleared."
          : "Recording shortcut could not be saved and applied.",
        detail
      );
    }
  }

  async function submitRecordingShortcut() {
    const nextShortcut = context.getRecordingShortcutDraft().trim();

    if (
      (context.getRecordingShortcutActionState() !== "idle" &&
        context.getRecordingShortcutActionState() !== "error") ||
      nextShortcut.length === 0
    ) {
      return;
    }

    await saveAndApplyRecordingShortcut(nextShortcut, "applying");
  }

  async function reapplySavedRecordingShortcut() {
    const savedShortcut = context.getSettingsDraft().shortcut;

    if (
      (context.getRecordingShortcutActionState() !== "idle" &&
        context.getRecordingShortcutActionState() !== "error") ||
      savedShortcut === null
    ) {
      return;
    }

    context.setRecordingShortcutActionState("reapplying");
    context.setRecordingShortcutError("");

    try {
      context.setRecordingShortcutStatus(await applyRecordingShortcut(savedShortcut));
      context.setRecordingShortcutDraft(savedShortcut);
      context.setRecordingShortcutActionState("idle");
    } catch (error) {
      const detail =
        error instanceof Error
          ? error.message
          : "Unable to re-apply the saved recording shortcut.";
      context.setRecordingShortcutActionState("error");
      context.setRecordingShortcutError(detail);
      reportSettingsError("Recording shortcut could not be re-applied.", detail);
    }
  }

  async function clearRecordingShortcutSetting() {
    if (!context.canClearRecordingShortcut()) {
      return;
    }

    context.setRecordingShortcutDraft("");
    await saveAndApplyRecordingShortcut(null, "clearing");
  }

  async function submitProviderApiKey() {
    const provider = context.getSettingsDraft().provider;
    const providerApiKeyDraftValue = context.getProviderApiKeyDraft().trim();

    if (
      provider === null ||
      context.getProviderApiKeyActionState() === "checking" ||
      context.getProviderApiKeyActionState() === "saving" ||
      context.getProviderApiKeyActionState() === "clearing" ||
      providerApiKeyDraftValue.length === 0
    ) {
      return;
    }

    context.setProviderApiKeyActionState("saving");
    context.setProviderApiKeyStatusDetail("");

    try {
      await saveProviderApiKey(provider, providerApiKeyDraftValue);
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      context.setProviderApiKeyDraft("");
      context.setProviderApiKeyPresence(true);
      context.setProviderApiKeyPresenceState("present");
      context.setProviderApiKeyActionState("idle");
      context.setProviderApiKeyStatusDetail("");
    } catch (error) {
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      const detail = summarizeProviderApiKeyFailure(readKeyError(error), "save");

      context.setProviderApiKeyActionState("error");
      context.setProviderApiKeyPresenceState(
        context.getProviderApiKeyPresence() ? "present" : "missing"
      );
      context.setProviderApiKeyStatusDetail(detail);
      reportSettingsError("API key could not be saved.", detail);
    }
  }

  async function removeProviderApiKey() {
    const provider = context.getSettingsDraft().provider;
    if (
      provider === null ||
      context.getProviderApiKeyActionState() === "checking" ||
      context.getProviderApiKeyActionState() === "saving" ||
      context.getProviderApiKeyActionState() === "clearing" ||
      !context.getProviderApiKeyPresence()
    ) {
      return;
    }

    context.setProviderApiKeyActionState("clearing");
    context.setProviderApiKeyStatusDetail("");

    try {
      const cleared = await clearProviderApiKey(provider);
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }

      context.setProviderApiKeyDraft("");
      context.setProviderApiKeyPresence(false);
      context.setProviderApiKeyPresenceState("missing");
      context.setProviderApiKeyActionState("idle");
      context.setProviderApiKeyStatusDetail(
        cleared
          ? "API key cleared from the OS keychain."
          : "No API key was stored in the OS keychain."
      );
    } catch (error) {
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      const detail = summarizeProviderApiKeyFailure(readKeyError(error), "clear");

      context.setProviderApiKeyActionState("error");
      context.setProviderApiKeyPresenceState(
        context.getProviderApiKeyPresence() ? "present" : "missing"
      );
      context.setProviderApiKeyStatusDetail(detail);
      reportSettingsError("API key could not be cleared.", detail);
    }
  }

  return {
    clearRecordingShortcutSetting,
    hydrateSettings,
    persistSettings,
    reapplySavedRecordingShortcut,
    refreshProviderApiKeyPresence,
    refreshRecordingShortcutStatus,
    removeProviderApiKey,
    saveAndApplyRecordingShortcut,
    submitProviderApiKey,
    submitRecordingShortcut,
    toggleSetting,
    updateLanguage,
    updateMicrophone,
    updateOpenRouterModel,
    updateProvider
  };
}
