import {
  applyRecordingShortcut,
  getRecordingShortcutStatus,
  type RecordingShortcutStatus
} from "$lib/native/shortcut";
import {
  clearProviderApiKey,
  saveProviderApiKey
} from "$lib/native/secret-store";
import {
  getTranscriptionProviderReadiness,
  installWhisperModel,
  loadAppSettings,
  saveAppSettings,
  type ModelDownloadProgress
} from "$lib/native/settings";
import { selectedTranscriptionModel } from "$lib/settings/schema";
import { type DraftToggleKey } from "$lib/stores/app-shell";
import type {
  ProviderSetupActionState,
  ProviderReadinessState,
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
  getProviderReady: () => boolean;
  setProviderReady: (value: boolean) => void;
  setProviderReadinessState: (value: ProviderReadinessState) => void;
  setProviderSetupActionState: (value: ProviderSetupActionState) => void;
  getProviderSetupActionState: () => ProviderSetupActionState;
  setProviderSetupStatusDetail: (value: string) => void;
  setWhisperModelDownload: (value: ModelDownloadProgress | null) => void;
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
  let latestReadinessCheck = 0;
  let isInstallingWhisperModel = false;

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
        const currentSettings = context.getSettingsDraft();
        const targetChanged = currentSettings.provider !== lastSavedSettings.provider ||
          selectedTranscriptionModel(currentSettings) !== selectedTranscriptionModel(lastSavedSettings);
        context.patchSettingsDraft(lastSavedSettings);
        if (targetChanged) {
          await refreshProviderReadiness();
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

  async function refreshProviderReadiness() {
    const settings = context.getSettingsDraft();
    const provider = settings.provider;
    const model = selectedTranscriptionModel(settings);
    const check = ++latestReadinessCheck;
    context.setProviderApiKeyDraft("");
    context.setProviderReady(false);
    context.setProviderSetupStatusDetail("");

    if (provider === null) {
      context.setProviderSetupActionState("idle");
      context.setProviderReadinessState("missing");
      return;
    }

    context.setProviderSetupActionState("checking");
    context.setProviderReadinessState("loading");

    try {
      const present = (await getTranscriptionProviderReadiness(provider, model)) === "ready";
      if (check === latestReadinessCheck && context.getSettingsDraft().provider === provider) {
        context.setProviderReady(present);
        context.setProviderReadinessState(present ? "present" : "missing");
        context.setProviderSetupActionState("idle");
      }
    } catch (error) {
      if (check === latestReadinessCheck && context.getSettingsDraft().provider === provider) {
        const detail = provider === "local-whisper"
          ? readErrorMessage(error) || "SpeakEx could not check the Whisper model."
          : summarizeProviderApiKeyFailure(readErrorMessage(error), "check");
        context.setProviderReadinessState("error");
        context.setProviderSetupActionState("error");
        context.setProviderSetupStatusDetail(detail);
        reportSettingsError("Transcription setup could not be checked.", detail);
      }
    }
  }

  function readErrorMessage(error: unknown): string {
    return typeof error === "string" ? error : error instanceof Error ? error.message : "";
  }

  function updateProvider(provider: ProviderId | null) {
    const settings = context.getSettingsDraft();
    const action = context.getProviderSetupActionState();
    if (settings.provider === provider || isInstallingWhisperModel ||
      action === "saving" || action === "clearing") {
      return;
    }

    void persistSettings({ ...settings, provider });
    void refreshProviderReadiness();
  }

  function updateOpenRouterModel(model: string) {
    void persistSettings({
      ...context.getSettingsDraft(),
      openRouterModel: model
    });
  }

  function updateWhisperModel(model: string) {
    const settings = context.getSettingsDraft();
    if (settings.provider !== "local-whisper" || isInstallingWhisperModel) {
      return;
    }

    void persistSettings({ ...settings, whisperModel: model });
    void refreshProviderReadiness();
  }

  async function installSelectedWhisperModel(model: string, sizeBytes: number) {
    if (context.getSettingsDraft().provider !== "local-whisper" || isInstallingWhisperModel ||
      context.getProviderSetupActionState() === "checking") {
      return;
    }

    isInstallingWhisperModel = true;
    let acceptProgress = true;
    context.setProviderSetupStatusDetail("");
    context.setWhisperModelDownload({ downloadedBytes: 0, totalBytes: sizeBytes });
    try {
      await installWhisperModel(model, (progress) => {
        if (acceptProgress) {
          context.setWhisperModelDownload(progress);
        }
      });
      acceptProgress = false;
      await refreshProviderReadiness();
    } catch (error) {
      const detail = readErrorMessage(error) || "SpeakEx could not install the Whisper model.";
      context.setProviderSetupStatusDetail(detail);
      reportSettingsError("Whisper model could not be installed.", detail);
    } finally {
      acceptProgress = false;
      isInstallingWhisperModel = false;
      context.setWhisperModelDownload(null);
    }
  }

  function updateLanguage(language: string) {
    const settings = context.getSettingsDraft();
    const key = settings.provider === "local-whisper" ? "whisperLanguage" : "defaultLanguage";
    void persistSettings({
      ...settings,
      [key]: language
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
      provider === null || provider === "local-whisper" ||
      context.getProviderSetupActionState() === "checking" ||
      context.getProviderSetupActionState() === "saving" ||
      context.getProviderSetupActionState() === "clearing" ||
      providerApiKeyDraftValue.length === 0
    ) {
      return;
    }

    context.setProviderSetupActionState("saving");
    context.setProviderSetupStatusDetail("");

    try {
      await saveProviderApiKey(provider, providerApiKeyDraftValue);
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      context.setProviderApiKeyDraft("");
      context.setProviderReady(true);
      context.setProviderReadinessState("present");
      context.setProviderSetupActionState("idle");
      context.setProviderSetupStatusDetail("");
    } catch (error) {
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      const detail = summarizeProviderApiKeyFailure(readErrorMessage(error), "save");

      context.setProviderSetupActionState("error");
      context.setProviderReadinessState(
        context.getProviderReady() ? "present" : "missing"
      );
      context.setProviderSetupStatusDetail(detail);
      reportSettingsError("API key could not be saved.", detail);
    }
  }

  async function removeProviderApiKey() {
    const provider = context.getSettingsDraft().provider;
    if (
      provider === null || provider === "local-whisper" ||
      context.getProviderSetupActionState() === "checking" ||
      context.getProviderSetupActionState() === "saving" ||
      context.getProviderSetupActionState() === "clearing" ||
      !context.getProviderReady()
    ) {
      return;
    }

    context.setProviderSetupActionState("clearing");
    context.setProviderSetupStatusDetail("");

    try {
      const cleared = await clearProviderApiKey(provider);
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }

      context.setProviderApiKeyDraft("");
      context.setProviderReady(false);
      context.setProviderReadinessState("missing");
      context.setProviderSetupActionState("idle");
      context.setProviderSetupStatusDetail(
        cleared
          ? "API key cleared from the OS keychain."
          : "No API key was stored in the OS keychain."
      );
    } catch (error) {
      if (context.getSettingsDraft().provider !== provider) {
        return;
      }
      const detail = summarizeProviderApiKeyFailure(readErrorMessage(error), "clear");

      context.setProviderSetupActionState("error");
      context.setProviderReadinessState(
        context.getProviderReady() ? "present" : "missing"
      );
      context.setProviderSetupStatusDetail(detail);
      reportSettingsError("API key could not be cleared.", detail);
    }
  }

  return {
    clearRecordingShortcutSetting,
    hydrateSettings,
    installSelectedWhisperModel,
    persistSettings,
    reapplySavedRecordingShortcut,
    refreshProviderReadiness,
    refreshRecordingShortcutStatus,
    removeProviderApiKey,
    saveAndApplyRecordingShortcut,
    submitProviderApiKey,
    submitRecordingShortcut,
    toggleSetting,
    updateLanguage,
    updateMicrophone,
    updateOpenRouterModel,
    updateWhisperModel,
    updateProvider
  };
}
