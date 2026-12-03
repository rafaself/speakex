import { derived, get, writable } from "svelte/store";
import {
  buildRecordingShortcutStatusMessage,
  buildWhisperLanguageOptions,
  resolveLanguageOptionLabel,
  type ShortcutActionState
} from "$lib/features/home/presenters";
import {
  getAutoPastePermission, listTranscriptionProviders, listenForAutoPastePermission,
  requestAutoPastePermission, type AutoPastePermission, type ModelDownloadProgress
} from "$lib/native/settings";
import { listenForRecordingShortcutChanges, type RecordingShortcutStatus } from "$lib/native/shortcut";
import { createDefaultAppSettings, selectedTranscriptionModel, type TranscriptionProvider } from "$lib/settings/schema";
import type { ProviderReadinessState, ProviderSetupActionState, SettingsDraft } from "$lib/types/app-shell";
import { createSettingsController } from "./controller";

const autoDetectLanguage = { value: "auto", label: "Auto-detect" };
const cloudLanguageOptions = [
  autoDetectLanguage,
  { value: "en-US", label: "English (US)" },
  { value: "pt-BR", label: "Português (Brasil)" }
];

interface SettingsState {
  draft: SettingsDraft;
  status: "idle" | "loading" | "saving" | "error";
  error: string;
  transcriptionProviders: TranscriptionProvider[];
  providerCatalogError: string;
  providerApiKeyDraft: string;
  providerReady: boolean;
  providerReadinessState: ProviderReadinessState;
  providerSetupActionState: ProviderSetupActionState;
  providerSetupStatusDetail: string;
  whisperModelDownload: ModelDownloadProgress | null;
  recordingShortcutDraft: string;
  recordingShortcutStatus: RecordingShortcutStatus | null;
  recordingShortcutActionState: ShortcutActionState;
  recordingShortcutError: string;
  autoPastePermission: AutoPastePermission;
  isRequestingAutoPastePermission: boolean;
}

export type RecorderSetup =
  | { kind: "ready"; modelLabel: string | null }
  | { kind: "checking" }
  | { kind: "choose" }
  | { kind: "configure"; providerLabel: string }
  | { kind: "install"; modelId: string; modelLabel: string; sizeBytes: number; error: string }
  | { kind: "installing"; modelLabel: string; percent: number };

export interface ProviderKeyView {
  providerApiKeyDraft: string;
  providerApiKeyStatusMessage: string;
  providerApiKeyPrimaryActionLabel: string;
  isProviderSetupBusy: boolean;
}

function presentRecorderSetup(
  state: SettingsState,
  provider: TranscriptionProvider | undefined,
  isReady: boolean,
  isBusy: boolean
): RecorderSetup {
  const modelId = selectedTranscriptionModel(state.draft) ?? provider?.defaultModel;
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
  if (provider?.setup === "apiKey") return { kind: "configure", providerLabel: provider.label };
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
    draft, status, error, transcriptionProviders, providerApiKeyDraft, providerReady,
    providerReadinessState, providerSetupActionState, providerSetupStatusDetail, whisperModelDownload,
    recordingShortcutDraft, recordingShortcutStatus, recordingShortcutActionState, recordingShortcutError
  } = state;
  const selectedProvider = transcriptionProviders.find((provider) => provider.id === draft.provider);
  const isProviderSetupChanging = providerSetupActionState === "saving" ||
    providerSetupActionState === "clearing" || whisperModelDownload !== null;
  const isProviderSetupBusy = providerSetupActionState === "checking" || isProviderSetupChanging;
  const readyProvider = selectedProvider && providerReady && providerReadinessState === "present" &&
    !isProviderSetupBusy && status !== "loading" && status !== "saving" ? selectedProvider : null;
  const whisperLanguageOptions = buildWhisperLanguageOptions(
    transcriptionProviders.find((provider) => provider.id === "local-whisper")?.languageHints ?? []
  );
  const useWhisper = draft.provider === "local-whisper";
  const selectedLanguage = useWhisper ? draft.whisperLanguage : draft.defaultLanguage;
  const languageOptions = useWhisper ? [autoDetectLanguage, ...whisperLanguageOptions] : cloudLanguageOptions;
  const allLanguageOptions = [...cloudLanguageOptions, ...whisperLanguageOptions];

  const savedShortcut = draft.shortcut;
  const shortcutDraft = recordingShortcutDraft.trim();
  const usesDesktopShortcutSetup = recordingShortcutStatus?.backend === "waylandPortal";
  const suggestedRecordingShortcut = usesDesktopShortcutSetup
    ? savedShortcut ?? recordingShortcutStatus?.requestedShortcut ?? "Ctrl+Alt+A"
    : null;
  const isRecordingShortcutBusy = recordingShortcutActionState === "loading" ||
    recordingShortcutActionState === "applying" || recordingShortcutActionState === "reapplying" ||
    recordingShortcutActionState === "clearing" || recordingShortcutStatus?.state === "registering";
  const activeRecordingShortcut = recordingShortcutStatus?.state === "active"
    ? recordingShortcutStatus.activeShortcut ?? recordingShortcutStatus.requestedShortcut
    : null;
  const providerKey: ProviderKeyView = {
    providerApiKeyDraft,
    providerApiKeyStatusMessage: providerSetupActionState === "checking"
      ? "Checking the OS keychain for a saved API key…"
      : providerSetupActionState === "saving"
        ? "Saving the API key to the OS keychain…"
        : providerSetupActionState === "clearing"
          ? "Clearing the API key from the OS keychain…"
          : providerSetupStatusDetail,
    providerApiKeyPrimaryActionLabel: providerSetupActionState === "saving"
      ? providerReady ? "Replacing…" : "Saving…"
      : providerReady ? "Replace saved key" : "Save key",
    isProviderSetupBusy: isProviderSetupBusy || status === "saving"
  };

  return {
    selectedProvider,
    readyProvider,
    allLanguageOptions,
    recorderSetup: presentRecorderSetup(
      state, selectedProvider, readyProvider !== null, status === "loading" || providerKey.isProviderSetupBusy
    ),
    providerKey,
    activeRecordingShortcut,
    suggestedRecordingShortcut,
    props: {
      ...providerKey,
      transcriptionProviders,
      providerCatalogError: state.providerCatalogError,
      selectedProvider,
      disableProviderSelection: status === "loading" || isProviderSetupChanging,
      whisperModelDownload,
      whisperModelStatusDetail: providerSetupStatusDetail,
      whisperModelChecking: providerSetupActionState === "checking",
      recordingShortcutDraft,
      settingsDraft: draft,
      languageOptions,
      selectedLanguage,
      providerReady,
      settingsStatusMessage: status === "loading"
        ? "Loading saved preferences…"
        : status === "saving"
          ? "Saving changes locally…"
          : status === "error"
            ? error
            : "Preferences are stored locally and secrets stay in the OS keychain.",
      canRemoveProviderApiKey: !isProviderSetupBusy && status !== "saving" && providerReady,
      recordingShortcutStatusMessage: buildRecordingShortcutStatusMessage(
        recordingShortcutActionState, recordingShortcutStatus, savedShortcut, recordingShortcutError
      ),
      autoPastePermission: state.autoPastePermission,
      isAutoPasteBusy: status === "loading" || status === "saving" ||
        state.isRequestingAutoPastePermission || state.autoPastePermission === "requesting",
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
    status: "loading",
    error: "",
    transcriptionProviders: [],
    providerCatalogError: "",
    providerApiKeyDraft: "",
    providerReady: false,
    providerReadinessState: "loading",
    providerSetupActionState: "checking",
    providerSetupStatusDetail: "",
    whisperModelDownload: null,
    recordingShortcutDraft: "",
    recordingShortcutStatus: null,
    recordingShortcutActionState: "loading",
    recordingShortcutError: "",
    autoPastePermission: "native",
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
    getProviderApiKeyDraft: () => read().providerApiKeyDraft,
    setProviderApiKeyDraft: (providerApiKeyDraft) => patch({ providerApiKeyDraft }),
    getProviderReady: () => read().providerReady,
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

  return {
    view,
    recordingPreferences,
    refreshProviderReadiness: controller.refreshProviderReadiness,
    async initialize() {
      await Promise.all([
        controller.hydrateSettings().then(controller.refreshProviderReadiness),
        listTranscriptionProviders().then((transcriptionProviders) => patch({ transcriptionProviders }))
          .catch(() => patch({ providerCatalogError: "SpeakeX could not load transcription providers." })),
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
      void permissionListener.then(getAutoPastePermission).then((autoPastePermission) => {
        if (!receivedPermissionUpdate) patch({ autoPastePermission });
      }).catch(() => undefined);
      return () => {
        void shortcutListener.then((unlisten) => unlisten?.());
        void permissionListener.then((unlisten) => unlisten?.());
      };
    },
    actions: {
      onUpdateProvider: controller.updateProvider,
      onUpdateOpenRouterModel: controller.updateOpenRouterModel,
      onUpdateWhisperModel: controller.updateWhisperModel,
      onInstallWhisperModel: controller.installSelectedWhisperModel,
      onEditProviderApiKey: (providerApiKeyDraft: string) => patch({ providerApiKeyDraft }),
      onEditRecordingShortcut: (recordingShortcutDraft: string) => patch({ recordingShortcutDraft }),
      onSubmitProviderApiKey: controller.submitProviderApiKey,
      onRemoveProviderApiKey: controller.removeProviderApiKey,
      onUpdateMicrophone: controller.updateMicrophone,
      onUpdateLanguage: controller.updateLanguage,
      onToggleSetting: controller.toggleSetting,
      async onRequestAutoPastePermission() {
        if (get(view).props.isAutoPasteBusy) return;
        patch({ isRequestingAutoPastePermission: true });
        try {
          await requestAutoPastePermission();
        } catch {
          patch({ autoPastePermission: "needsPermission" });
        } finally {
          patch({ isRequestingAutoPastePermission: false });
        }
      },
      onSubmitRecordingShortcut: () => controller.submitRecordingShortcut(get(view).suggestedRecordingShortcut),
      onReapplyRecordingShortcut: controller.reapplySavedRecordingShortcut,
      onClearRecordingShortcut: controller.clearRecordingShortcutSetting
    }
  };
}

export interface RecordingPreferences {
  draft: SettingsDraft;
  transcriptionProviders: TranscriptionProvider[];
  selectedProvider: TranscriptionProvider | undefined;
  readyProvider: TranscriptionProvider | null;
  activeShortcut: string | null;
  languageOptions: Array<{ value: string; label: string }>;
}
