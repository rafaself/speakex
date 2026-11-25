import { createRecordingInputOptions, getAppStatusForPhase } from "$lib/stores/app-shell";
import {
  cancelRecording,
  discardCompletedRecording,
  getRecordingStatus,
  listRecordingInputDevices,
  startRecording,
  stopRecording,
  type ActiveRecordingSession,
  type RecordingInputDevice,
  type RecordingStatus
} from "$lib/native/recording";
import {
  getCompletedTranscriptionStatus,
  runCompletedRecordingTranscription,
  type CompletedTranscriptionStatus,
  type RecordingSubmission,
  type RunCompletedRecordingTranscriptionResult,
  type Transcript
} from "$lib/native/transcription";
import type { TranscriptionProvider } from "$lib/settings/schema";
import type { RecordedAudioMetadata, SettingsDraft } from "$lib/types/app-shell";

import {
  buildActiveRecordingStatus,
  buildCompletedManualStatus,
  buildCompletedRecordingStatus,
  buildDurationSummaryLabel,
  buildFallbackRecordingStatus,
  buildMissingManualRecordingStatus,
  buildRecordingTimingFromRecordedAudio,
  buildRecordingTimingFromStatus,
  buildRetainedRecordedAudio
} from "./status";

const recordingStatusPollIntervalMs = 1000;
const recordingDevicesPollIntervalMs = 3000;

function extractErrorDetail(error: unknown, fallback: string): string {
  if (error instanceof Error && error.message.trim() !== "") {
    return error.message;
  }

  if (typeof error === "string" && error.trim() !== "") {
    return error.trim();
  }

  if (typeof error === "object" && error !== null && "message" in error) {
    const message = error.message;

    if (typeof message === "string" && message.trim() !== "") {
      return message.trim();
    }
  }

  return fallback;
}

function summarizeTranscriptionFailure(detail: string): string {
  const normalized = detail.replace(/\s+/gu, " ").trim();

  if (normalized === "") {
    return "SpeakEx could not determine the transcription failure cause.";
  }

  if (/^secure storage is unavailable$/iu.test(normalized)) {
    return "Secure storage is unavailable, so SpeakEx could not read the provider API key.";
  }

  if (/^failed to read audio input /iu.test(normalized)) {
    return "SpeakEx could not read the recorded audio file from disk.";
  }

  const withoutBody = normalized.replace(/^Transcription failed:\s*/iu, "").replace(/\s*\([^)]*\)$/u, "").trim();
  const summarized = withoutBody.endsWith(".") ? withoutBody : `${withoutBody}.`;

  return summarized.length > 200 ? `${summarized.slice(0, 197).trimEnd()}...` : summarized;
}

function summarizeRecordingFailure(detail: string): string {
  const normalized = detail.replace(/\s+/gu, " ").trim();

  if (normalized === "") {
    return "SpeakEx could not determine the recording failure cause.";
  }

  const withoutPrefix = normalized
    .replace(/^failed to start recording:\s*/iu, "")
    .replace(/^failed to stop recording:\s*/iu, "")
    .replace(/^failed to cancel recording:\s*/iu, "")
    .replace(/^failed to read recording status:\s*/iu, "");
  const summarized = withoutPrefix.endsWith(".") ? withoutPrefix : `${withoutPrefix}.`;

  return summarized.length > 200 ? `${summarized.slice(0, 197).trimEnd()}...` : summarized;
}

export interface LatestManualOutcomeSettings {
  autoCopy: boolean;
  saveAudioFiles: boolean;
  saveTranscriptionHistory: boolean;
}

interface RecordingControllerContext {
  getSettingsDraft: () => SettingsDraft;
  getAvailableRecordingDevices: () => RecordingInputDevice[];
  setAvailableRecordingDevices: (devices: RecordingInputDevice[]) => void;
  setRecordingDevicesState: (state: "loading" | "ready" | "error") => void;
  setRecordingDevicesError: (message: string) => void;
  setRecordingInputOptions: (options: RecordingInputDevice[], selectedMicrophone: string) => void;
  getActiveRecordingSession: () => ActiveRecordingSession | null;
  setActiveRecordingSession: (session: ActiveRecordingSession | null) => void;
  getAppStatusPhase: () => string;
  getRecordedAudio: () => RecordedAudioMetadata | null;
  setAppStatus: (status: ReturnType<typeof getAppStatusForPhase>) => void;
  syncIdleStatus: (detail?: string) => void;
  getSelectedMicrophoneLabel: () => string;
  getSelectedMicrophoneUnavailable: () => boolean;
  getRecordingCommandState: () => "starting" | "stopping" | "cancelling" | null;
  setRecordingCommandState: (state: "starting" | "stopping" | "cancelling" | null) => void;
  getCanStartRecording: () => boolean;
  getCanDiscardRecording: () => boolean;
  getCanConfirmRecordingAndTranscribe: () => boolean;
  getCanRunManualTranscription: () => boolean;
  getManualSubmission: () => RecordingSubmission | null;
  getReadyProvider: () => TranscriptionProvider | null;
  setCompletedTranscriptionStatus: (value: CompletedTranscriptionStatus | null) => void;
  resolveSelectedDeviceName: () => string | null;
  resolveRecordingLimitMs: () => number;
  setLatestRecordingStatus: (status: RecordingStatus | null) => void;
  resetTranscriptionRun: (options?: { clearCompletedRecordingMetadata?: boolean }) => void;
  setLatestCompletedRecordingMetadata: (value: RecordedAudioMetadata | null) => void;
  setLatestTranscript: (value: Transcript | null) => void;
  setLatestManualTranscriptionResult: (
    value: RunCompletedRecordingTranscriptionResult | null
  ) => void;
  setActiveTranscriptionCommand: (value: "manual" | null) => void;
  getTranscribableRecordedAudio: () => RecordedAudioMetadata | null;
  getManualOutcomeSettingsSnapshot: () => LatestManualOutcomeSettings;
  loadHistoryEntries: (preferredSelectionId: string | null) => Promise<void>;
  formatDuration: (durationMs: number | null) => string;
  formatFileName: (path: string) => string;
  hiddenManualNotificationCompletedMessage: string;
  hiddenManualNotificationFailedMessage: string;
  reportErrorLog: (entry: { scope: string; summary: string; detail: string }) => Promise<void>;
}

export function createRecordingController(context: RecordingControllerContext) {
  let recordingStatusPoller: number | null = null;
  let recordingDevicesPoller: number | null = null;
  let isRefreshingRecordingStatus = false;
  let lastCompletedSessionId: string | null = null;
  let awaitingCompletedStatus: string | null = null;

  function reportRecordingError(scope: string, summary: string, detail: string) {
    void context.reportErrorLog({
      scope,
      summary,
      detail
    });
  }

  function areRecordingDevicesEqual(
    currentDevices: RecordingInputDevice[],
    nextDevices: RecordingInputDevice[]
  ) {
    return (
      currentDevices.length === nextDevices.length &&
      currentDevices.every(
        (device, index) =>
          device.name === nextDevices[index]?.name &&
          device.label === nextDevices[index]?.label &&
          device.isDefault === nextDevices[index]?.isDefault
      )
    );
  }

  function stopRecordingStatusPolling() {
    if (recordingStatusPoller === null) {
      return;
    }

    window.clearInterval(recordingStatusPoller);
    recordingStatusPoller = null;
  }

  function startRecordingStatusPolling() {
    if (recordingStatusPoller !== null) {
      return;
    }

    recordingStatusPoller = window.setInterval(() => {
      void syncRecorderFromNative();
    }, recordingStatusPollIntervalMs);
  }

  function stopRecordingDevicePolling() {
    if (recordingDevicesPoller === null) {
      return;
    }

    window.clearInterval(recordingDevicesPoller);
    recordingDevicesPoller = null;
  }

  function startRecordingDevicePolling() {
    if (recordingDevicesPoller !== null) {
      return;
    }

    recordingDevicesPoller = window.setInterval(() => {
      if (
        context.getActiveRecordingSession() !== null ||
        context.getRecordingCommandState() !== null
      ) {
        return;
      }

      void refreshRecordingDevices({ showLoading: false, suppressErrors: true });
      void syncRecorderFromNative(true);
    }, recordingDevicesPollIntervalMs);
  }

  async function refreshRecordingDevices(options?: {
    showLoading?: boolean;
    suppressErrors?: boolean;
  }) {
    const showLoading = options?.showLoading ?? true;
    const suppressErrors = options?.suppressErrors ?? false;

    if (showLoading) {
      context.setRecordingDevicesState("loading");
    }

    context.setRecordingDevicesError("");

    try {
      const devices = await listRecordingInputDevices();
      const currentDevices = context.getAvailableRecordingDevices();

      if (showLoading || !areRecordingDevicesEqual(currentDevices, devices)) {
        context.setAvailableRecordingDevices(devices);
        context.setRecordingInputOptions(devices, context.getSettingsDraft().selectedMicrophone);
      }

      context.setRecordingDevicesState("ready");
    } catch (error) {
      if (suppressErrors) {
        return;
      }

      const detail = error instanceof Error ? error.message : "Unable to load recording input devices";

      context.setAvailableRecordingDevices([]);
      context.setRecordingDevicesError(detail);
      context.setRecordingInputOptions([], context.getSettingsDraft().selectedMicrophone);
      context.setRecordingDevicesState("error");
      reportRecordingError("recording", "Recording devices could not be loaded.", detail);
    }

    if (context.getActiveRecordingSession() === null && context.getAppStatusPhase() === "idle") {
      context.syncIdleStatus();
    }
  }

  async function loadRecordingDevices() {
    await refreshRecordingDevices();
    startRecordingDevicePolling();
  }

  async function syncRecorderFromNative(suppressErrors = false) {
    if (isRefreshingRecordingStatus) {
      return;
    }

    isRefreshingRecordingStatus = true;

    try {
      const status = await getRecordingStatus();
      context.setLatestRecordingStatus(status);
      await applyNativeRecordingStatus(status);
    } catch (error) {
      const detail = extractErrorDetail(error, "Unable to refresh the native recording status.");
      const summary = summarizeRecordingFailure(detail);

      if (
        !suppressErrors &&
        context.getActiveRecordingSession() !== null &&
        context.getRecordingCommandState() === null
      ) {
        stopRecordingStatusPolling();
        context.setActiveRecordingSession(null);
        context.setAppStatus(
          getAppStatusForPhase("error", {
            detail,
            transcriptPreview:
              `SpeakEx could not refresh the current recording status: ${summary} No transcription ran automatically.`,
            inputLabel: context.getSelectedMicrophoneLabel(),
            recordingTiming: null,
            recordedAudio: context.getRecordedAudio()
          })
        );
        reportRecordingError("recording", "Recording status could not be refreshed.", detail);
      }
    } finally {
      isRefreshingRecordingStatus = false;
    }
  }

  async function applyNativeRecordingStatus(status: RecordingStatus) {
    if (context.getAppStatusPhase() === "transcribing") {
      return;
    }

    const isActivePhase =
      status.phase === "starting" ||
      status.phase === "recording" ||
      status.phase === "stopping" ||
      status.phase === "cancelling";

    if (isActivePhase && status.activeSessionId && status.inputDeviceName) {
      context.setActiveRecordingSession({
        id: status.activeSessionId,
        inputDeviceName: status.inputDeviceName
      });
      context.setAppStatus(
        buildActiveRecordingStatus({
          status,
          selectedMicrophoneLabel: context.getSelectedMicrophoneLabel(),
          formatDuration: context.formatDuration
        })
      );
      startRecordingStatusPolling();
      return;
    }

    stopRecordingStatusPolling();

    const activeRecordingSession = context.getActiveRecordingSession();

    if (
      status.lastCompletedSessionId !== null &&
      status.lastCompletedSessionId !== lastCompletedSessionId &&
      (activeRecordingSession === null || status.lastCompletedSessionId === activeRecordingSession.id) &&
      context.getRecordingCommandState() === null
    ) {
      await finalizeCompletedRecording(status);
      return;
    }

    if (status.phase === "idle" && context.getRecordingCommandState() === null) {
      const sessionId = awaitingCompletedStatus;
      if (sessionId !== null && context.getRecordedAudio()?.sessionId === sessionId) {
        await refreshCompletedStatus(sessionId);
      }
      if (activeRecordingSession !== null) {
        context.setActiveRecordingSession(null);
        context.syncIdleStatus("Recording ended before an audio file was available.");
      } else if (context.getAppStatusPhase() === "idle") {
        context.syncIdleStatus();
      }
    }
  }

  async function refreshCompletedStatus(sessionId: string) {
    try {
      const status = await getCompletedTranscriptionStatus(sessionId);
      if (context.getRecordedAudio()?.sessionId === sessionId) {
        context.setCompletedTranscriptionStatus(status);
      }
      awaitingCompletedStatus = null;
    } catch {
      // A shortcut transcription may still hold the session lock.
      awaitingCompletedStatus = sessionId;
    }
  }

  async function finalizeCompletedRecording(status: RecordingStatus) {
    const recordingTiming = buildRecordingTimingFromStatus(status);

    context.setRecordingCommandState("stopping");
    context.setAppStatus(
      getAppStatusForPhase("recording", {
        headline: status.limitReached ? "Maximum duration reached." : "Finalizing recorded audio.",
        detail: status.limitReached
          ? `Capture stopped automatically after reaching the ${context.formatDuration(status.maxDurationMs)} limit. Finalizing the local recording now.`
          : "Recording has stopped. Finalizing the local recording now.",
        transcriptPreview: status.limitReached
          ? "The app is preparing the completed recording after the automatic safety stop. No transcription will run automatically."
          : "The app is preparing the completed recording metadata. No transcription will run automatically.",
        inputLabel: status.inputDeviceName ?? context.getSelectedMicrophoneLabel(),
        durationLabel: buildDurationSummaryLabel(recordingTiming, {
          formatDuration: context.formatDuration
        }),
        recordingTiming,
        recordedAudio: null
      })
    );

    try {
      const stoppedRecording = await stopRecording();
      context.setActiveRecordingSession(null);
      context.resetTranscriptionRun({ clearCompletedRecordingMetadata: true });
      lastCompletedSessionId = stoppedRecording.sessionId;
      const completedStatus = buildCompletedRecordingStatus({
        stoppedRecording,
        maxDurationMs: context.resolveRecordingLimitMs(),
        formatDuration: context.formatDuration,
        formatFileName: context.formatFileName
      });
      context.setLatestCompletedRecordingMetadata(completedStatus.recordedAudio);
      context.setAppStatus(completedStatus);
      await refreshCompletedStatus(stoppedRecording.sessionId);
    } catch (error) {
      const detail =
        error instanceof Error ? error.message : "Unable to finalize the completed recording.";
      const summary = summarizeRecordingFailure(detail);

      context.setActiveRecordingSession(null);
      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview: status.limitReached
            ? `The recorder hit the hard time limit, and SpeakEx could not finish loading the completed recording metadata: ${summary} No transcription ran automatically.`
            : `SpeakEx could not finish loading the completed recording metadata: ${summary} No transcription ran automatically.`,
          inputLabel: status.inputDeviceName ?? context.getSelectedMicrophoneLabel(),
          durationLabel: buildDurationSummaryLabel(recordingTiming, {
            formatDuration: context.formatDuration
          }),
          recordingTiming,
          recordedAudio: null
        })
      );
      reportRecordingError("recording", "Completed recording metadata could not be finalized.", detail);
    } finally {
      context.setRecordingCommandState(null);
    }
  }

  async function beginRecording() {
    if (!context.getCanStartRecording()) {
      if (context.getSelectedMicrophoneUnavailable()) {
        const detail =
          "The saved microphone is unavailable. Choose one of the loaded inputs before starting a recording.";
        context.setAppStatus(
          getAppStatusForPhase("error", {
            detail,
            transcriptPreview:
              "The recorder was not started because the current microphone selection does not match any available device.",
            inputLabel: context.getSelectedMicrophoneLabel(),
            recordedAudio: null
          })
        );
        reportRecordingError("recording", "Recording could not start with the selected microphone.", detail);
      }

      return;
    }

    context.setRecordingCommandState("starting");
    context.resetTranscriptionRun({ clearCompletedRecordingMetadata: true });
    awaitingCompletedStatus = null;

    try {
      const session = await startRecording(context.resolveSelectedDeviceName());
      context.setActiveRecordingSession(session);
      context.setAppStatus(
        buildActiveRecordingStatus({
          status: buildFallbackRecordingStatus(session, context.resolveRecordingLimitMs()),
          selectedMicrophoneLabel: context.getSelectedMicrophoneLabel(),
          formatDuration: context.formatDuration
        })
      );
      await syncRecorderFromNative(true);
      startRecordingStatusPolling();
    } catch (error) {
      const detail = error instanceof Error ? error.message : "Unable to start the recorder.";
      const summary = summarizeRecordingFailure(detail);

      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview:
            `Recording could not start: ${summary} Check the selected microphone and try again.`,
          inputLabel: context.getSelectedMicrophoneLabel(),
          recordedAudio: null
        })
      );
      reportRecordingError("recording", "Recording could not start.", detail);
    } finally {
      context.setRecordingCommandState(null);
    }
  }

  async function discardRecording() {
    if (!context.getCanDiscardRecording()) {
      return;
    }

    context.setRecordingCommandState("cancelling");
    stopRecordingStatusPolling();
    const activeRecordingSession = context.getActiveRecordingSession();

    try {
      let cancelledSessionId = activeRecordingSession?.id ?? "unknown";
      let deletedAudioPath: string | null = null;

      const completed = context.getTranscribableRecordedAudio();
      const cancelled = activeRecordingSession !== null
        ? await cancelRecording()
        : completed !== null
          ? await discardCompletedRecording(completed.sessionId)
          : null;
      if (cancelled !== null) {
        cancelledSessionId = cancelled.sessionId;
        deletedAudioPath = cancelled.deletedAudioPath;
      }

      context.setLatestRecordingStatus(null);
      context.setActiveRecordingSession(null);
      context.resetTranscriptionRun({ clearCompletedRecordingMetadata: true });
      context.syncIdleStatus(
        deletedAudioPath
          ? `Recording ${cancelledSessionId} was cancelled and the temporary file was deleted from local storage.`
          : `Recording ${cancelledSessionId} was discarded.`
      );
    } catch (error) {
      const detail = error instanceof Error ? error.message : "Unable to cancel the recorder.";
      const summary = summarizeRecordingFailure(detail);

      context.setActiveRecordingSession(null);
      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview:
            `Recording could not be cancelled: ${summary} Retry only after confirming the recorder returned to idle.`,
          inputLabel: context.getSelectedMicrophoneLabel(),
          recordedAudio: null
        })
      );
      reportRecordingError("recording", "Recording could not be cancelled.", detail);
    } finally {
      context.setRecordingCommandState(null);
    }
  }

  async function runTranscriptionForRecordedAudio(
    recordedAudio: RecordedAudioMetadata,
    submission: RecordingSubmission
  ) {
    const manualOutcomeSettings = context.getManualOutcomeSettingsSnapshot();

    context.setActiveTranscriptionCommand("manual");
    context.setAppStatus(
      getAppStatusForPhase("transcribing", {
        headline: "Transcription is running.",
        inputLabel: recordedAudio.inputDeviceName,
        detail: submission.kind === "retryLocal"
          ? "SpeakEx is finishing local save and cleanup."
          : "SpeakEx is transcribing the recording.",
        transcriptTitle: "Transcription in progress",
        transcriptPreview: context.formatFileName(recordedAudio.path),
        durationLabel: context.formatDuration(recordedAudio.durationMs),
        recordingTiming: buildRecordingTimingFromRecordedAudio(recordedAudio),
        recordedAudio
      })
    );

    try {
      const status = await getCompletedTranscriptionStatus(recordedAudio.sessionId);
      context.setCompletedTranscriptionStatus(status);
      if (
        status === null ||
        (submission.kind === "retryLocal" ? !status.canRetryLocalSteps : !status.hasAudio && !status.hasResult)
      ) {
        const detail = `The completed recording is no longer available at ${recordedAudio.path}.`;
        context.setLatestCompletedRecordingMetadata(recordedAudio);
        context.setAppStatus(
          buildMissingManualRecordingStatus({
            recordedAudio,
            detail,
            transcriptPreview: `The recorded audio file is gone, so transcription cannot start and Retry transcription stays hidden. Record again to create a fresh file before transcribing. ${context.hiddenManualNotificationFailedMessage}`,
            formatDuration: context.formatDuration
          })
        );
        reportRecordingError("transcription", "Recorded audio file is no longer available for transcription.", detail);
        return;
      }

      const result = await runCompletedRecordingTranscription(recordedAudio.sessionId, submission);
      const retainedRecordedAudio = buildRetainedRecordedAudio(recordedAudio, result);
      context.setCompletedTranscriptionStatus({
        attemptedProvider: submission.kind === "retryLocal"
          ? status.attemptedProvider
          : submission.kind === "switchProvider" ? submission.provider : submission.expectedProvider,
        hasResult: true,
        hasAudio: retainedRecordedAudio !== null,
        canRetryLocalSteps: Boolean(result.historyError || result.audioDeleteError)
      });

      context.setLatestTranscript(result.transcript);
      context.setLatestManualTranscriptionResult(result);
      context.setLatestCompletedRecordingMetadata(recordedAudio);
      context.setAppStatus(
        buildCompletedManualStatus({
          result,
          recordedAudio,
          retainedRecordedAudio,
          settings: manualOutcomeSettings,
          hiddenManualNotificationCompletedMessage: context.hiddenManualNotificationCompletedMessage,
          formatDuration: context.formatDuration
        })
      );

      if (result.historySaved) {
        await context.loadHistoryEntries(result.historyId);
      }
    } catch (error) {
      const manualFailureDetail = extractErrorDetail(
        error,
        "Unable to finish the transcription flow."
      );
      const manualFailureSummary = summarizeTranscriptionFailure(manualFailureDetail);
      const status = await getCompletedTranscriptionStatus(recordedAudio.sessionId).catch(() => undefined);
      if (status !== undefined) {
        context.setCompletedTranscriptionStatus(status);
      }
      const retryableRecordedAudio = status === undefined || status?.hasAudio || status?.canRetryLocalSteps
        ? recordedAudio
        : null;

      context.setLatestCompletedRecordingMetadata(recordedAudio);
      context.setAppStatus(
        getAppStatusForPhase("error", {
          inputLabel: recordedAudio.inputDeviceName,
          detail: manualFailureDetail,
          transcriptPreview:
            retryableRecordedAudio === null
              ? `Transcription did not finish. ${manualFailureSummary} The recorded audio file is unavailable. ${context.hiddenManualNotificationFailedMessage}`
              : `Transcription did not finish. ${manualFailureSummary} You can retry from SpeakEx. ${context.hiddenManualNotificationFailedMessage}`,
          durationLabel: context.formatDuration(recordedAudio.durationMs),
          recordingTiming: buildRecordingTimingFromRecordedAudio(recordedAudio),
          recordedAudio: retryableRecordedAudio
        })
      );
      reportRecordingError("transcription", manualFailureSummary, manualFailureDetail);
    } finally {
      context.setActiveTranscriptionCommand(null);
    }
  }

  async function confirmRecordingAndTranscribe() {
    if (!context.getCanConfirmRecordingAndTranscribe()) {
      return;
    }

    const provider = context.getReadyProvider();
    context.setRecordingCommandState("stopping");
    stopRecordingStatusPolling();

    try {
      const stoppedRecording = await stopRecording();
      const completedStatus = buildCompletedRecordingStatus({
        stoppedRecording,
        maxDurationMs: context.resolveRecordingLimitMs(),
        formatDuration: context.formatDuration,
        formatFileName: context.formatFileName
      });
      const recordedAudio = completedStatus.recordedAudio;
      lastCompletedSessionId = stoppedRecording.sessionId;

      context.setActiveRecordingSession(null);
      context.setLatestCompletedRecordingMetadata(recordedAudio);
      context.setAppStatus(completedStatus);
      context.setRecordingCommandState(null);

      if (recordedAudio !== null && provider !== null) {
        await runTranscriptionForRecordedAudio(recordedAudio, {
          kind: "transcribe",
          expectedProvider: provider.id
        });
      }
    } catch (error) {
      const detail =
        error instanceof Error
          ? error.message
          : "Unable to stop the recorder.";
      const summary = summarizeRecordingFailure(detail);

      context.setActiveRecordingSession(null);
      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview:
            `SpeakEx could not finish the recording before starting transcription: ${summary} Retry after confirming the recorder returned to idle.`,
          inputLabel: context.getSelectedMicrophoneLabel(),
          recordedAudio: null
        })
      );
      reportRecordingError("recording", "Recording could not be finished before transcription.", detail);
    } finally {
      context.setRecordingCommandState(null);
    }
  }

  async function startManualTranscription() {
    const transcribableRecordedAudio = context.getTranscribableRecordedAudio();
    const submission = context.getManualSubmission();

    if (!context.getCanRunManualTranscription() || transcribableRecordedAudio === null || submission === null) {
      return;
    }

    await runTranscriptionForRecordedAudio(transcribableRecordedAudio, submission);
  }

  return {
    beginRecording,
    confirmRecordingAndTranscribe,
    discardRecording,
    loadRecordingDevices,
    startManualTranscription,
    stopRecordingDevicePolling,
    stopRecordingStatusPolling,
    syncRecorderFromNative
  };
}
