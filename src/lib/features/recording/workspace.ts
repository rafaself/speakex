import { derived, get, writable, type Readable } from "svelte/store";
import { buildIdleAppStatus } from "$lib/features/home/idle-status";
import { formatDuration, formatFileName, resolveLanguageOptionLabel } from "$lib/features/home/presenters";
import type { RecordingPreferences } from "$lib/features/settings/workspace";
import {
  setRecordingMeterEnabled,
  type ActiveRecordingSession,
  type RecordingInputDevice,
  type RecordingStatus,
  type ShortcutHistoryWarning
} from "$lib/native/recording";
import type {
  CompletedTranscriptionStatus, RecordingSubmission, RunCompletedRecordingTranscriptionResult, Transcript
} from "$lib/native/transcription";
import type { AppStatus, RecordedAudioMetadata } from "$lib/types/app-shell";
import { createRecordingInputOptions, getAppStatusForPhase, resolveRecordingInput } from "./app-status";
import { createRecordingController } from "./controller";
import { collectOutcomeWarnings } from "./status";

const fallbackRecordingLimitMs = 15 * 60 * 1000;

interface RecorderState {
  status: AppStatus;
  completedTranscription: CompletedTranscriptionStatus | null;
  activeTranscription: "manual" | null;
  transcript: Transcript | null;
  editedText: string;
  outcome: RunCompletedRecordingTranscriptionResult | null;
  completedRecording: RecordedAudioMetadata | null;
  deviceStatus: "loading" | "ready" | "error";
  deviceError: string;
  devices: RecordingInputDevice[];
  command: "starting" | "stopping" | "cancelling" | null;
  session: ActiveRecordingSession | null;
  nativeStatus: RecordingStatus | null;
  livePhrases: string[];
  liveDraft: { stable: string; tail: string } | null;
  livePreviewPaused: boolean;
  shortcutHistoryWarning: ShortcutHistoryWarning | null;
}

function presentRecorder(state: RecorderState, preferences: RecordingPreferences) {
  const { draft, selectedProvider, readyProvider, languageOptions } = preferences;
  const selectedMicrophone = resolveRecordingInput(state.devices, draft.selectedMicrophone);
  const recordingInputOptions = createRecordingInputOptions(state.devices);
  const microphoneFallbackMessage = selectedMicrophone && draft.selectedMicrophone !== "default" &&
    selectedMicrophone.name !== draft.selectedMicrophone
      ? `Saved microphone disconnected. Using ${selectedMicrophone.label}.`
      : "";
  const transcribableAudio = state.status.recordedAudio;
  const isRunningTranscription = state.activeTranscription !== null;
  const recorderIdle = state.session === null && !isRunningTranscription;
  const canStartRecording = state.deviceStatus === "ready" && state.command === null &&
    recorderIdle && selectedMicrophone !== undefined && readyProvider !== null;
  const canDiscardRecording = (state.session !== null || transcribableAudio !== null) &&
    state.command === null && !isRunningTranscription;
  const canConfirmRecordingAndTranscribe = state.session !== null && state.command === null && !isRunningTranscription;
  const canRetryLocalSteps = state.completedTranscription?.canRetryLocalSteps ??
    Boolean(state.outcome?.historyError || state.outcome?.audioDeleteError);
  const attemptedProvider = state.completedTranscription?.attemptedProvider ?? null;
  const switchingProvider = attemptedProvider !== null && selectedProvider !== undefined &&
    attemptedProvider !== selectedProvider.id;
  const manualSubmission = (
    canRetryLocalSteps
      ? { kind: "retryLocal" }
      : readyProvider && switchingProvider && state.completedTranscription?.hasAudio
        ? { kind: "switchProvider", provider: readyProvider.id }
        : readyProvider && !switchingProvider && !state.completedTranscription?.hasResult &&
            (state.completedTranscription?.hasAudio ?? true)
          ? { kind: "transcribe", expectedProvider: readyProvider.id }
          : null
  ) satisfies RecordingSubmission | null;
  const canRunManualTranscription = transcribableAudio !== null && manualSubmission !== null &&
    recorderIdle && state.command === null;
  const manualTranscriptionActionLabel = canRetryLocalSteps
    ? "Retry local save"
    : switchingProvider
      ? `Transcribe with ${selectedProvider?.label} instead`
      : selectedProvider && attemptedProvider
        ? `Retry transcription with ${selectedProvider.label}`
        : selectedProvider
          ? `Transcribe with ${selectedProvider.label}`
          : "Run transcription";

  return {
    recorderIdle,
    manualSubmission,
    shortcutHistoryWarning: state.shortcutHistoryWarning,
    systemDefaultInput: state.devices.find((device) => device.isDefault)?.label,
    detectedLanguage: state.transcript?.language ?? state.outcome?.transcript.language ?? null,
    microphone: {
      selectedMicrophoneValue: selectedMicrophone?.name ?? "",
      recordingInputOptions,
      recordingDevicesStatusMessage: state.deviceStatus === "loading"
        ? "Loading available microphones…"
        : state.deviceStatus === "error"
          ? state.deviceError
          : !selectedMicrophone
            ? "No microphones are available right now."
            : microphoneFallbackMessage
    },
    props: {
      workflowError: state.status.phase === "error" ? state.status.transcriptPreview : "",
      outcomeWarnings: state.outcome ? collectOutcomeWarnings(state.outcome) : [],
      recordingSession: state.session,
      recordingStatus: state.nativeStatus,
      livePhrases: state.livePhrases,
      liveDraft: state.liveDraft,
      livePreviewPaused: state.livePreviewPaused,
      recordingCommand: state.command,
      isRunningTranscription,
      isRetryingLocal: canRetryLocalSteps,
      transcript: state.transcript,
      editedText: state.editedText,
      transcriptLanguage: resolveLanguageOptionLabel(state.transcript?.language ?? null, languageOptions) ??
        state.transcript?.language ?? null,
      transcriptProviderLabel: preferences.transcriptionProviders.find((provider) =>
        provider.id === state.transcript?.provider)?.label ?? state.transcript?.provider ?? "",
      recordedAudio: transcribableAudio ?? state.completedRecording,
      canStartRecording,
      canDiscardRecording,
      canConfirmRecordingAndTranscribe,
      hasTranscribableRecordedAudio: transcribableAudio !== null,
      canRunManualTranscription,
      canRetryLocalSteps,
      manualTranscriptionActionLabel,
      transcriptionProviderOnStop: readyProvider?.label ?? null,
      microphoneLabel: selectedMicrophone?.label ?? "",
      microphoneMessage: state.deviceStatus === "error"
        ? state.deviceError
        : state.deviceStatus === "ready" && !selectedMicrophone
          ? "Connect a microphone to start recording."
          : microphoneFallbackMessage,
      providerLabel: selectedProvider?.label ?? null,
      recordingShortcut: preferences.activeShortcut
    }
  };
}

export type RecorderWorkspace = ReturnType<typeof createRecorderWorkspace>;

interface RecorderWorkspaceContext {
  preferences: Readable<RecordingPreferences>;
  refreshProviderReadiness: () => Promise<void>;
  loadHistoryEntries: (preferredSelectionId: string | null) => Promise<void>;
  reportErrorLog: (entry: { scope: string; summary: string; detail: string }) => Promise<void>;
}

export function createRecorderWorkspace(context: RecorderWorkspaceContext) {
  const state = writable<RecorderState>({
    status: getAppStatusForPhase("idle"),
    completedTranscription: null,
    activeTranscription: null,
    transcript: null,
    editedText: "",
    outcome: null,
    completedRecording: null,
    deviceStatus: "loading",
    deviceError: "",
    devices: [],
    command: null,
    session: null,
    nativeStatus: null,
    livePhrases: [],
    liveDraft: null,
    livePreviewPaused: false,
    shortcutHistoryWarning: null
  });
  const read = () => get(state);
  const preferences = () => get(context.preferences);
  const patch = (value: Partial<RecorderState>) => state.update((current) => ({ ...current, ...value }));
  const view = derived([state, context.preferences], ([$state, $preferences]) => presentRecorder($state, $preferences));

  function selectedMicrophone() {
    return resolveRecordingInput(read().devices, preferences().draft.selectedMicrophone);
  }

  function syncIdleStatus(detail?: string) {
    const { deviceStatus, deviceError } = read();
    const input = selectedMicrophone();
    patch({
      status: buildIdleAppStatus({
        recordingDevicesState: deviceStatus,
        recordingDevicesError: deviceError,
        hasRecordingInput: input !== undefined,
        selectedMicrophoneLabel: input?.label ?? "No microphone",
        detail
      })
    });
  }

  function syncIfIdle() {
    const { session, status } = read();
    if (session === null && status.phase === "idle") {
      syncIdleStatus();
    }
  }

  const controller = createRecordingController({
    setAvailableRecordingDevices: (devices) => patch({ devices }),
    setRecordingDevicesState: (deviceStatus) => patch({ deviceStatus }),
    setRecordingDevicesError: (deviceError) => patch({ deviceError }),
    getActiveRecordingSession: () => read().session,
    setActiveRecordingSession: (session) => patch({
      session,
      ...(session?.id === read().session?.id
        ? {}
        : { livePhrases: [], liveDraft: null, livePreviewPaused: false })
    }),
    onLivePreview({ sessionId, update }) {
      const { session, command, livePhrases } = read();
      if (session?.id !== sessionId || command === "stopping" || command === "cancelling") return;
      switch (update.kind) {
        case "draft":
          patch({ liveDraft: update });
          break;
        case "phrase":
          patch({
            liveDraft: null,
            livePhrases: update.text ? [...livePhrases.slice(-2), update.text] : livePhrases
          });
          break;
        case "paused":
          patch({ liveDraft: null, livePreviewPaused: true });
          break;
      }
    },
    onShortcutHistoryWarning: (shortcutHistoryWarning) => patch({ shortcutHistoryWarning }),
    getAppStatusPhase: () => read().status.phase,
    getRecordedAudio: () => read().status.recordedAudio,
    setAppStatus: (status) => patch({ status }),
    syncIdleStatus,
    getSelectedMicrophoneLabel: () => selectedMicrophone()?.label ?? "No microphone",
    getRecordingCommandState: () => read().command,
    setRecordingCommandState: (command) => patch({ command }),
    getCanStartRecording: () => get(view).props.canStartRecording,
    getCanDiscardRecording: () => get(view).props.canDiscardRecording,
    getCanConfirmRecordingAndTranscribe: () => get(view).props.canConfirmRecordingAndTranscribe,
    getCanRunManualTranscription: () => get(view).props.canRunManualTranscription,
    getManualSubmission: () => get(view).manualSubmission,
    getReadyProvider: () => preferences().readyProvider,
    setCompletedTranscriptionStatus: (completedTranscription) => patch({ completedTranscription }),
    refreshProviderReadiness: context.refreshProviderReadiness,
    resolveRecordingLimitMs: () => {
      const { nativeStatus, status } = read();
      return nativeStatus?.maxDurationMs ?? status.recordingTiming?.maxDurationMs ??
        status.recordedAudio?.maxDurationMs ?? fallbackRecordingLimitMs;
    },
    setLatestRecordingStatus: (nativeStatus) => patch({ nativeStatus }),
    resetTranscriptionRun: (options) => patch({
      transcript: null,
      editedText: "",
      outcome: null,
      ...(options?.clearCompletedRecordingMetadata ? { completedRecording: null, completedTranscription: null } : {})
    }),
    setLatestCompletedRecordingMetadata: (completedRecording) => patch({ completedRecording }),
    setLatestTranscript: (transcript) => {
      const previous = read().transcript;
      if (transcript === null || previous?.text !== transcript.text || previous?.provider !== transcript.provider ||
          previous?.model !== transcript.model) {
        patch({ transcript, editedText: transcript?.text ?? "" });
      } else {
        patch({ transcript });
      }
    },
    setLatestManualTranscriptionResult: (outcome) => {
      const { shortcutHistoryWarning, status } = read();
      const retryFinished = outcome?.historyError === null && shortcutHistoryWarning !== null &&
        shortcutHistoryWarning.sessionId === status.recordedAudio?.sessionId;
      patch({ outcome, ...(retryFinished ? { shortcutHistoryWarning: null } : {}) });
    },
    setActiveTranscriptionCommand: (activeTranscription) => patch({ activeTranscription }),
    getTranscribableRecordedAudio: () => read().status.recordedAudio,
    getManualOutcomeSettingsSnapshot: () => {
      const { autoCopy, saveAudioFiles } = preferences().draft;
      return { autoCopy, saveAudioFiles };
    },
    loadHistoryEntries: context.loadHistoryEntries,
    formatDuration,
    formatFileName,
    hiddenManualNotificationCompletedMessage:
      "If SpeakeX was hidden when this transcription finished, you may also have seen a desktop notification.",
    hiddenManualNotificationFailedMessage:
      "If SpeakeX was hidden when this transcription failed, you may also have seen a generic desktop notification. The detailed error stays in SpeakeX.",
    reportErrorLog: context.reportErrorLog
  });

  return {
    view,
    syncIfIdle,
    async initialize() {
      await controller.initialize();
      syncIfIdle();
    },
    setMeterEnabled(enabled: boolean) {
      void setRecordingMeterEnabled(enabled).catch(() => undefined);
    },
    dispose: controller.dispose,
    refreshMicrophones: controller.loadRecordingDevices,
    dismissShortcutHistoryWarning: () => patch({ shortcutHistoryWarning: null }),
    actions: {
      onBeginRecording: controller.beginRecording,
      onDiscardRecording: controller.discardRecording,
      onConfirmRecordingAndTranscribe: controller.confirmRecordingAndTranscribe,
      onStartManualTranscription: controller.startManualTranscription,
      onEditTranscript: (editedText: string) => patch({ editedText })
    }
  };
}
