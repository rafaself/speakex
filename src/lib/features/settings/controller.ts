import {
  applyRecordingShortcut,
  getRecordingShortcutStatus,
  type RecordingShortcutStatus
} from "$lib/native/shortcut";
import {
  getTranscriptionProviderReadiness,
  installWhisperModel,
  loadAppSettings,
  saveAppSettings,
  type ModelDownloadProgress
} from "$lib/native/settings";
import {
  isRecordingLimitMinutes, localWhisperProviderId, normalizeAppSettings, type DraftToggleKey
} from "$lib/settings/schema";
import type {
  ProviderSetupActionState,
  ProviderReadinessState,
  SettingsDraft
} from "$lib/types/app-shell";

interface SettingsControllerContext {
  getSettingsDraft: () => SettingsDraft;
  patchSettingsDraft: (value: Partial<SettingsDraft>) => void;
  setSettingsState: (state: "idle" | "loading" | "saving" | "error") => void;
  setSettingsError: (message: string) => void;
  syncIdleRecorder: () => void;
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
      const persistedSettings = normalizeAppSettings(await loadAppSettings());

      context.patchSettingsDraft(persistedSettings);
      lastSavedSettings = persistedSettings;
      context.setRecordingShortcutDraft(persistedSettings.shortcut ?? "");
      context.setSettingsState("idle");
      return true;
    } catch (error) {
      const detail = error instanceof Error ? error.message : "Unable to load saved preferences";
      context.setSettingsError(detail);
      context.setSettingsState("error");
      reportSettingsError("Saved preferences could not be loaded.", detail);
      return false;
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

      context.syncIdleRecorder();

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
        const targetChanged = currentSettings.whisperModel !== lastSavedSettings.whisperModel;
        context.patchSettingsDraft(lastSavedSettings);
        if (targetChanged) {
          await refreshProviderReadiness();
        }
        context.syncIdleRecorder();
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
    const { whisperModel } = context.getSettingsDraft();
    const check = ++latestReadinessCheck;
    context.setProviderReady(false);
    context.setProviderSetupStatusDetail("");
    context.setProviderSetupActionState("checking");
    context.setProviderReadinessState("loading");

    try {
      const present = (await getTranscriptionProviderReadiness(localWhisperProviderId, whisperModel)) === "ready";
      if (check !== latestReadinessCheck) return;
      context.setProviderReady(present);
      context.setProviderReadinessState(present ? "present" : "missing");
      context.setProviderSetupActionState("idle");
    } catch (error) {
      if (check !== latestReadinessCheck) return;
      const detail = readErrorMessage(error) || "SpeakeX could not check the Whisper model.";
      context.setProviderReadinessState("error");
      context.setProviderSetupActionState("error");
      context.setProviderSetupStatusDetail(detail);
      reportSettingsError("Transcription setup could not be checked.", detail);
    }
  }

  function readErrorMessage(error: unknown): string {
    return typeof error === "string" ? error : error instanceof Error ? error.message : "";
  }

  function updateWhisperModel(model: string) {
    const settings = context.getSettingsDraft();
    if (isInstallingWhisperModel) {
      return;
    }

    void persistSettings({ ...settings, whisperModel: model });
    void refreshProviderReadiness();
  }

  async function installSelectedWhisperModel(model: string, sizeBytes: number) {
    if (isInstallingWhisperModel ||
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
      const detail = readErrorMessage(error) || "SpeakeX could not install the Whisper model.";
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
    void persistSettings({
      ...settings,
      whisperLanguage: language
    });
  }

  function updateMicrophone(selectedMicrophone: string) {
    void persistSettings({
      ...context.getSettingsDraft(),
      selectedMicrophone
    });
  }

  function updateRecordingLimit(value: string) {
    const draft = context.getSettingsDraft();
    const minutes = Number(value);
    if (isRecordingLimitMinutes(minutes) && minutes !== draft.recordingLimitMinutes) {
      void persistSettings({ ...draft, recordingLimitMinutes: minutes });
    }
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
      if (shortcut !== null) {
        const status = await applyRecordingShortcut(shortcut);
        context.setRecordingShortcutStatus(status);
        if (status.state !== "active") {
          context.setRecordingShortcutActionState("idle");
          return false;
        }
      }

      await persistSettings(
        {
          ...context.getSettingsDraft(),
          shortcut
        },
        { rethrow: true }
      );

      const savedShortcut = context.getSettingsDraft().shortcut;
      context.setRecordingShortcutDraft(savedShortcut ?? "");
      if (shortcut === null) context.setRecordingShortcutStatus(await applyRecordingShortcut(null));
      context.setRecordingShortcutActionState("idle");
      return true;
    } catch (error) {
      const detail = readErrorMessage(error) || (action === "clearing"
        ? "Unable to clear the saved recording shortcut."
        : "Unable to save and apply the recording shortcut.");
      context.setRecordingShortcutActionState("error");
      context.setRecordingShortcutError(detail);
      reportSettingsError(
        action === "clearing"
          ? "Recording shortcut could not be cleared."
          : "Recording shortcut could not be saved and applied.",
        detail
      );
      return false;
    }
  }

  async function submitRecordingShortcut(suggestedShortcut: string | null = null, capturedShortcut?: string) {
    const nextShortcut = capturedShortcut ?? (context.getRecordingShortcutDraft().trim() || suggestedShortcut || "");

    if (
      (context.getRecordingShortcutActionState() !== "idle" &&
        context.getRecordingShortcutActionState() !== "error") ||
      nextShortcut.length === 0
    ) {
      return;
    }

    return saveAndApplyRecordingShortcut(nextShortcut, "applying");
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

  return {
    clearRecordingShortcutSetting,
    hydrateSettings,
    installSelectedWhisperModel,
    persistSettings,
    reapplySavedRecordingShortcut,
    refreshProviderReadiness,
    refreshRecordingShortcutStatus,
    saveAndApplyRecordingShortcut,
    submitRecordingShortcut,
    toggleSetting,
    updateLanguage,
    updateMicrophone,
    updateRecordingLimit,
    updateWhisperModel
  };
}
