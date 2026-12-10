import { derived, get, writable } from "svelte/store";
import {
  buildRecordingShortcutStatusMessage,
  buildWhisperLanguageOptions,
  resolveLanguageOptionLabel,
  type ShortcutActionState
} from "$lib/features/home/presenters";
import { defaultRecordingShortcut } from "$lib/features/shortcut/presenter";
import {
  getAutoPastePermission, getTranscriptionProviderReadiness, listTranscriptionProviders, listenForAutoPastePermission,
  requestAutoPastePermission, type AutoPastePermission, type ModelDownloadProgress
} from "$lib/native/settings";
import { listenForRecordingShortcutChanges, type RecordingShortcutStatus } from "$lib/native/shortcut";
import { createDefaultAppSettings, localWhisperProviderId, type ExternalTranscriptDelivery, type TranscriptionProvider } from "$lib/settings/schema";
import type { ProviderReadinessState, ProviderSetupActionState, SettingsDraft } from "$lib/types/app-shell";
import { createSettingsController } from "./controller";

const autoDetectLanguage = { value: "auto", label: "Auto-detect" };
const historicalLanguageOptions = [
  { value: "en-US", label: "English (US)" },
  { value: "pt-BR", label: "Português (Brasil)" }
];

interface SettingsState {
  draft: SettingsDraft;
  hasLoadedSettings: boolean;
  status: "idle" | "loading" | "saving" | "error";
  error: string;
  transcriptionProviders: TranscriptionProvider[];
  providerCatalogError: string;
  providerCatalogLoading: boolean;
  providerReady: boolean;
  providerReadinessState: ProviderReadinessState;
  providerSetupActionState: ProviderSetupActionState;
  providerSetupStatusDetail: string;
  whisperModelDownload: ModelDownloadProgress | null;
  recordingShortcutDraft: string;
  recordingShortcutStatus: RecordingShortcutStatus | null;
  recordingShortcutActionState: ShortcutActionState;
  recordingShortcutError: string;
  autoPastePermission: AutoPastePermission | null;
  isRequestingAutoPastePermission: boolean;
}

export type RecorderSetup =
  | { kind: "ready"; modelLabel: string | null }
  | { kind: "checking" }
  | { kind: "choose" }
  | { kind: "install"; modelId: string; modelLabel: string; sizeBytes: number; error: string }
  | { kind: "installing"; modelLabel: string; percent: number };

function presentRecorderSetup(
  state: SettingsState,
  provider: TranscriptionProvider | undefined,
  isReady: boolean,
  isBusy: boolean
): RecorderSetup {
  const modelId = state.draft.whisperModel ?? provider?.defaultModel;
  const model = provider?.models.find(({ id }) => id === modelId);

  if (isReady) return { kind: "ready", modelLabel: model?.label ?? null };
  if (state.whisperModelDownload) {
    const { downloadedBytes, totalBytes } = state.whisperModelDownload;
    return {
      kind: "installing",
      modelLabel: model?.label ?? "Whisper model",
      percent: totalBytes > 0 ? Math.min(100, Math.floor(100 * downloadedBytes / totalBytes)) : 0
    };
  }
  if (isBusy) return { kind: "checking" };
  if (model?.downloadSizeBytes) {
    return {
      kind: "install",
      modelId: model.id,
      modelLabel: model.label,
      sizeBytes: model.downloadSizeBytes,
      error: state.providerSetupStatusDetail
    };
  }
  return { kind: "choose" };
}

function presentSettings(state: SettingsState) {
  const {
    draft, status, error, transcriptionProviders, providerReady,
    providerReadinessState, providerSetupActionState, providerSetupStatusDetail, whisperModelDownload,
    recordingShortcutDraft, recordingShortcutStatus, recordingShortcutActionState, recordingShortcutError
  } = state;
  const selectedProvider = transcriptionProviders.find(({ id }) => id === localWhisperProviderId);
  const isModelDownloading = whisperModelDownload !== null;
  const isProviderSetupBusy = providerSetupActionState === "checking" || isModelDownloading || status === "saving";
  const readyProvider = selectedProvider && providerReady && providerReadinessState === "present" &&
    !isProviderSetupBusy && status !== "loading" ? selectedProvider : null;
  const languageOptions = [autoDetectLanguage, ...buildWhisperLanguageOptions(selectedProvider?.languageHints ?? [])];
  const allLanguageOptions = [...languageOptions, ...historicalLanguageOptions];

  const savedShortcut = draft.shortcut;
  const shortcutDraft = recordingShortcutDraft.trim();
  const usesDesktopShortcutSetup = recordingShortcutStatus?.backend === "waylandPortal";
  const suggestedRecordingShortcut = usesDesktopShortcutSetup
    ? savedShortcut ?? recordingShortcutStatus?.requestedShortcut ?? defaultRecordingShortcut
    : null;
  const isRecordingShortcutBusy = recordingShortcutActionState === "loading" ||
    recordingShortcutActionState === "applying" || recordingShortcutActionState === "reapplying" ||
    recordingShortcutActionState === "clearing" || recordingShortcutStatus?.state === "registering";
  const activeRecordingShortcut = recordingShortcutStatus?.state === "active"
    ? recordingShortcutStatus.activeShortcut ?? recordingShortcutStatus.requestedShortcut
    : null;

  return {
    selectedProvider,
    readyProvider,
    allLanguageOptions,
    recorderSetup: presentRecorderSetup(
      state, selectedProvider, readyProvider !== null, status === "loading" || isProviderSetupBusy
    ),
    activeRecordingShortcut,
    suggestedRecordingShortcut,
    defaultRecordingShortcut,
    recordingShortcutStatus,
    recordingShortcutError,
    providerCatalogLoading: state.providerCatalogLoading,
    isLoading: status === "loading",
    isSaving: status === "saving",
    settingsError: status === "error" ? error : "",
    offerHistorySaving: state.hasLoadedSettings && !draft.saveTranscriptionHistory,
    props: {
      isProviderSetupBusy,
      transcriptionProviders,
      providerCatalogError: state.providerCatalogError,
      selectedProvider,
      disableModelSelection: status === "loading" || isModelDownloading,
      whisperModelDownload,
      whisperModelStatusDetail: providerSetupStatusDetail,
      whisperModelChecking: providerSetupActionState === "checking",
      recordingShortcutDraft,
      settingsDraft: draft,
      isSettingsLoading: status === "loading",
      languageOptions,
      selectedLanguage: draft.whisperLanguage,
      providerReady,
      settingsStatusMessage: status === "loading"
        ? "Loading saved preferences…"
        : status === "saving"
          ? "Saving changes locally…"
          : status === "error"
            ? error
            : "",
      recordingShortcutStatusMessage: buildRecordingShortcutStatusMessage(
        recordingShortcutActionState, recordingShortcutStatus, savedShortcut, recordingShortcutError
      ),
      autoPastePermission: state.autoPastePermission,
      isAutoPasteBusy: status === "loading" || status === "saving" ||
        state.isRequestingAutoPastePermission || state.autoPastePermission === null ||
        state.autoPastePermission === "requesting",
      usesDesktopShortcutSetup,
      isRecordingShortcutBusy,
      recordingShortcutPrimaryActionLabel: usesDesktopShortcutSetup
        ? isRecordingShortcutBusy ? "Waiting for desktop…" : "Enable global shortcut"
        : recordingShortcutActionState === "applying" ? "Saving and activating…" : "Save and activate",
      canSubmitRecordingShortcut: !isRecordingShortcutBusy && (usesDesktopShortcutSetup
        ? recordingShortcutStatus?.state !== "active" ||
          (shortcutDraft !== "" && shortcutDraft !== recordingShortcutStatus.requestedShortcut)
        : shortcutDraft.length > 0 && (shortcutDraft !== savedShortcut ||
          recordingShortcutStatus?.state !== "active" || activeRecordingShortcut !== shortcutDraft)),
      canReapplyRecordingShortcut: !isRecordingShortcutBusy && savedShortcut !== null,
      canClearRecordingShortcut: !isRecordingShortcutBusy &&
        (savedShortcut !== null || shortcutDraft.length > 0 ||
          (usesDesktopShortcutSetup
            ? recordingShortcutStatus?.state === "active"
            : Boolean(recordingShortcutStatus?.activeShortcut ?? recordingShortcutStatus?.requestedShortcut)))
    }
  };
}

export function labelAutoDetectLanguage(view: ReturnType<typeof presentSettings>, detectedCode: string | null) {
  const detected = resolveLanguageOptionLabel(detectedCode, view.allLanguageOptions);
  return view.props.languageOptions.map((option) =>
    option.value === "auto" && detected !== null
      ? { ...option, label: `Auto-detect (${detected})` }
      : option
  );
}

interface SettingsWorkspaceContext {
  syncIdleRecorder: () => void;
  reportErrorLog: (entry: { scope: string; summary: string; detail: string }) => Promise<void>;
}

export function createSettingsWorkspace(context: SettingsWorkspaceContext) {
  const state = writable<SettingsState>({
    draft: createDefaultAppSettings(),
    hasLoadedSettings: false,
    status: "loading",
    error: "",
    transcriptionProviders: [],
    providerCatalogError: "",
    providerCatalogLoading: true,
    providerReady: false,
    providerReadinessState: "loading",
    providerSetupActionState: "checking",
    providerSetupStatusDetail: "",
    whisperModelDownload: null,
    recordingShortcutDraft: "",
    recordingShortcutStatus: null,
    recordingShortcutActionState: "loading",
    recordingShortcutError: "",
    autoPastePermission: null,
    isRequestingAutoPastePermission: false
  });
  const view = derived(state, presentSettings);
  const recordingPreferences = derived(view, (settings): RecordingPreferences => ({
    draft: settings.props.settingsDraft,
    transcriptionProviders: settings.props.transcriptionProviders,
    selectedProvider: settings.selectedProvider,
    readyProvider: settings.readyProvider,
    activeShortcut: settings.activeRecordingShortcut,
    languageOptions: settings.allLanguageOptions
  }));
  const read = () => get(state);
  const patch = (value: Partial<SettingsState>) => state.update((current) => ({ ...current, ...value }));

  const controller = createSettingsController({
    getSettingsDraft: () => read().draft,
    patchSettingsDraft: (value) => patch({ draft: { ...read().draft, ...value } }),
    setSettingsState: (status) => patch({ status }),
    setSettingsError: (error) => patch({ error }),
    syncIdleRecorder: context.syncIdleRecorder,
    setProviderReady: (providerReady) => patch({ providerReady }),
    setProviderReadinessState: (providerReadinessState) => patch({ providerReadinessState }),
    setProviderSetupActionState: (providerSetupActionState) => patch({ providerSetupActionState }),
    getProviderSetupActionState: () => read().providerSetupActionState,
    setProviderSetupStatusDetail: (providerSetupStatusDetail) => patch({ providerSetupStatusDetail }),
    setWhisperModelDownload: (whisperModelDownload) => patch({ whisperModelDownload }),
    getRecordingShortcutDraft: () => read().recordingShortcutDraft,
    setRecordingShortcutDraft: (recordingShortcutDraft) => patch({ recordingShortcutDraft }),
    setRecordingShortcutStatus: (recordingShortcutStatus) => patch({ recordingShortcutStatus }),
    getRecordingShortcutActionState: () => read().recordingShortcutActionState,
    setRecordingShortcutActionState: (recordingShortcutActionState) => patch({ recordingShortcutActionState }),
    setRecordingShortcutError: (recordingShortcutError) => patch({ recordingShortcutError }),
    canClearRecordingShortcut: () => get(view).props.canClearRecordingShortcut,
    reportErrorLog: context.reportErrorLog
  });

  async function loadProviderCatalog() {
    patch({ providerCatalogError: "", providerCatalogLoading: true });
    try {
      const transcriptionProviders = (await listTranscriptionProviders())
        .filter(({ id }) => id === localWhisperProviderId);
      patch({
        transcriptionProviders,
        providerCatalogError: transcriptionProviders.length ? "" : "SpeakeX could not load Local Whisper."
      });
    } catch {
      patch({ providerCatalogError: "SpeakeX could not load Local Whisper." });
    } finally {
      patch({ providerCatalogLoading: false });
    }
  }

  async function requestKeyboardAccess() {
    if (get(view).props.isAutoPasteBusy) return;
    patch({ isRequestingAutoPastePermission: true });
    try {
      await requestAutoPastePermission();
    } catch {
      patch({ autoPastePermission: "needsPermission" });
    } finally {
      patch({ isRequestingAutoPastePermission: false });
    }
  }

  async function enableHistoryWithAudio() {
    const { hasLoadedSettings, status, draft } = read();
    if (!hasLoadedSettings || status === "saving" || draft.saveTranscriptionHistory) return;

    await controller.persistSettings({
      ...draft,
      saveTranscriptionHistory: true,
      saveAudioFiles: true
    }, { rethrow: true });
  }

  return {
    view,
    recordingPreferences,
    refreshProviderReadiness: controller.refreshProviderReadiness,
    enableHistoryWithAudio,
    async initialize() {
      await Promise.all([
        controller.hydrateSettings().then((hasLoadedSettings) => {
          patch({ hasLoadedSettings });
          return controller.refreshProviderReadiness();
        }),
        loadProviderCatalog(),
        controller.refreshRecordingShortcutStatus(false)
      ]);
    },
    listenForChanges() {
      const shortcutListener = listenForRecordingShortcutChanges((recordingShortcutStatus) =>
        patch({ recordingShortcutStatus })
      ).catch(() => undefined);
      let receivedPermissionUpdate = false;
      const permissionListener = listenForAutoPastePermission((autoPastePermission) => {
        receivedPermissionUpdate = true;
        patch({ autoPastePermission });
      }).catch(() => undefined);
      void permissionListener.then(getAutoPastePermission).catch(() => "needsPermission" as const)
        .then((autoPastePermission) => {
          if (!receivedPermissionUpdate) patch({ autoPastePermission });
        });
      return () => {
        void shortcutListener.then((unlisten) => unlisten?.());
        void permissionListener.then((unlisten) => unlisten?.());
      };
    },
    actions: {
      onReloadProviderCatalog: loadProviderCatalog,
      async listInstalledWhisperModels() {
        const models = get(view).selectedProvider?.models ?? [];
        const statuses = await Promise.allSettled(
          models.map(({ id }) => getTranscriptionProviderReadiness(localWhisperProviderId, id))
        );
        return new Set(models.filter((_, index) => {
          const status = statuses[index];
          return status.status === "fulfilled" && status.value === "ready";
        }).map(({ id }) => id));
      },
      onUpdateWhisperModel: controller.updateWhisperModel,
      onInstallWhisperModel: controller.installSelectedWhisperModel,
      onEditRecordingShortcut: (recordingShortcutDraft: string) => patch({ recordingShortcutDraft }),
      onUpdateMicrophone: controller.updateMicrophone,
      onUpdateRecordingLimit: controller.updateRecordingLimit,
      onUpdateLanguage: controller.updateLanguage,
      onToggleSetting: controller.toggleSetting,
      onRequestAutoPastePermission: requestKeyboardAccess,
      onUpdateExternalTranscriptDelivery(externalTranscriptDelivery: ExternalTranscriptDelivery) {
        const { isAutoPasteBusy, settingsDraft } = get(view).props;
        if (isAutoPasteBusy || settingsDraft.externalTranscriptDelivery === externalTranscriptDelivery) return;
        void controller.persistSettings({ ...settingsDraft, externalTranscriptDelivery });
      },
      onSubmitRecordingShortcut: () => controller.submitRecordingShortcut(get(view).suggestedRecordingShortcut),
      onApplyCapturedRecordingShortcut: (shortcut: string) => controller.submitRecordingShortcut(null, shortcut),
      onReapplyRecordingShortcut: controller.reapplySavedRecordingShortcut,
      onClearRecordingShortcut: controller.clearRecordingShortcutSetting
    }
  };
}

export type SettingsWorkspace = ReturnType<typeof createSettingsWorkspace>;

export interface RecordingPreferences {
  draft: SettingsDraft;
  transcriptionProviders: TranscriptionProvider[];
  selectedProvider: TranscriptionProvider | undefined;
  readyProvider: TranscriptionProvider | null;
  activeShortcut: string | null;
  languageOptions: Array<{ value: string; label: string }>;
}
