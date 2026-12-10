import { getAppStatusForPhase } from "$lib/features/recording/app-status";
import {
  cancelRecording,
  discardCompletedRecording,
  getCompletedRecording,
  getRecordingStatus,
  listenForRecordingUpdates,
  listRecordingInputDevices,
  startRecording,
  stopRecording,
  type ActiveRecordingSession,
  type LivePreviewUpdate,
  type RecordingInputDevice,
  type RecordingStatus,
  type RecordingUpdate,
  type ShortcutHistoryWarning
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
import type { RecordedAudioMetadata } from "$lib/types/app-shell";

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
    return "SpeakeX could not determine the transcription failure cause.";
  }

  if (/^secure storage is unavailable$/iu.test(normalized)) {
    return "Secure storage is unavailable, so SpeakeX could not read the provider API key.";
  }

  if (/^failed to read audio input /iu.test(normalized)) {
    return "SpeakeX could not read the recorded audio file from disk.";
  }

  const withoutBody = normalized.replace(/^Transcription failed:\s*/iu, "").replace(/\s*\([^)]*\)$/u, "").trim();
  const summarized = withoutBody.endsWith(".") ? withoutBody : `${withoutBody}.`;

  return summarized.length > 200 ? `${summarized.slice(0, 197).trimEnd()}...` : summarized;
}

function summarizeRecordingFailure(detail: string): string {
  const normalized = detail.replace(/\s+/gu, " ").trim();

  if (normalized === "") {
    return "SpeakeX could not determine the recording failure cause.";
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
}

interface RecordingControllerContext {
  setAvailableRecordingDevices: (devices: RecordingInputDevice[]) => void;
  setRecordingDevicesState: (state: "loading" | "ready" | "error") => void;
  setRecordingDevicesError: (message: string) => void;
  getActiveRecordingSession: () => ActiveRecordingSession | null;
  setActiveRecordingSession: (session: ActiveRecordingSession | null) => void;
  onLivePreview: (update: LivePreviewUpdate) => void;
  onShortcutHistoryWarning: (warning: ShortcutHistoryWarning) => void;
  getAppStatusPhase: () => string;
  getRecordedAudio: () => RecordedAudioMetadata | null;
  setAppStatus: (status: ReturnType<typeof getAppStatusForPhase>) => void;
  syncIdleStatus: (detail?: string) => void;
  getSelectedMicrophoneLabel: () => string;
  getRecordingCommandState: () => "starting" | "stopping" | "cancelling" | null;
  setRecordingCommandState: (state: "starting" | "stopping" | "cancelling" | null) => void;
  getCanStartRecording: () => boolean;
  getCanDiscardRecording: () => boolean;
  getCanConfirmRecordingAndTranscribe: () => boolean;
  getCanRunManualTranscription: () => boolean;
  getManualSubmission: () => RecordingSubmission | null;
  getReadyProvider: () => TranscriptionProvider | null;
  setCompletedTranscriptionStatus: (value: CompletedTranscriptionStatus | null) => void;
  refreshProviderReadiness: () => Promise<void>;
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
  let disposed = false;
  let unlisten: (() => void) | undefined;
  let deviceRevision = 0;
  let statusRevision = 0;
  let lastCompletedSessionId: string | null = null;

  function reportRecordingError(scope: string, summary: string, detail: string) {
    void context.reportErrorLog({
      scope,
      summary,
      detail
    });
  }

  function showRecordingDevices(devices: RecordingInputDevice[]) {
    context.setAvailableRecordingDevices(devices);
    context.setRecordingDevicesError("");
    context.setRecordingDevicesState("ready");
    if (context.getActiveRecordingSession() === null && context.getAppStatusPhase() === "idle") {
      context.syncIdleStatus();
    }
  }

  function showDeviceError(detail: string) {
    context.setAvailableRecordingDevices([]);
    context.setRecordingDevicesError(detail);
    context.setRecordingDevicesState("error");
    reportRecordingError("recording", "Recording devices could not be loaded.", detail);
  }

  async function loadRecordingDevices() {
    const revision = deviceRevision;
    try {
      const devices = await listRecordingInputDevices();
      if (!disposed && revision === deviceRevision) showRecordingDevices(devices);
    } catch (error) {
      if (!disposed && revision === deviceRevision) {
        showDeviceError(extractErrorDetail(error, "Unable to load recording input devices"));
      }
    }
  }

  async function loadRecordingStatus() {
    const revision = statusRevision;
    try {
      const status = await getRecordingStatus();
      if (!disposed && revision === statusRevision) {
        context.setLatestRecordingStatus(status);
        await applyNativeRecordingStatus(status);
      }
    } catch (error) {
      if (!disposed && revision === statusRevision) {
        reportRecordingError("recording", "Recording status could not be loaded.",
          extractErrorDetail(error, "Unable to load the native recording status."));
      }
    }
  }

  function applyRecordingUpdate(update: RecordingUpdate) {
    if (disposed) return;

    switch (update.kind) {
      case "inputDevices":
        deviceRevision += 1;
        showRecordingDevices(update.value);
        break;
      case "inputDevicesError":
        deviceRevision += 1;
        showDeviceError(update.value);
        break;
      case "status":
        statusRevision += 1;
        context.setLatestRecordingStatus(update.value);
        void applyNativeRecordingStatus(update.value);
        break;
      case "livePreview":
        context.onLivePreview(update.value);
        break;
      case "captureError":
        statusRevision += 1;
        if (context.getActiveRecordingSession() !== null && context.getRecordingCommandState() === null) {
          context.setLatestRecordingStatus(null);
          context.setActiveRecordingSession(null);
          context.setAppStatus(getAppStatusForPhase("error", {
            detail: update.value,
            transcriptPreview: summarizeRecordingFailure(update.value),
            inputLabel: context.getSelectedMicrophoneLabel(),
            recordedAudio: context.getRecordedAudio()
          }));
          reportRecordingError("recording", "Recording was interrupted.", update.value);
        }
        break;
      case "shortcutTranscriptionFinished":
        if (context.getRecordedAudio()?.sessionId === update.value) {
          void refreshCompletedStatus(update.value);
        }
        break;
      case "historyChanged":
        void context.loadHistoryEntries(null);
        break;
      case "shortcutHistoryWarning":
        context.onShortcutHistoryWarning(update.value);
        break;
    }
  }

  async function initialize() {
    try {
      const cleanup = await listenForRecordingUpdates(applyRecordingUpdate);
      if (disposed) {
        cleanup();
        return;
      }
      unlisten = cleanup;
    } catch (error) {
      if (disposed) return;
      reportRecordingError("recording", "Recorder updates could not be subscribed.",
        extractErrorDetail(error, "Unable to subscribe to native recording updates."));
    }
    await Promise.all([loadRecordingDevices(), loadRecordingStatus()]);
  }

  async function applyNativeRecordingStatus(status: RecordingStatus) {
    if (context.getAppStatusPhase() === "transcribing") {
      return;
    }

    const isActivePhase =
      status.phase === "recording" ||
      status.phase === "stopping" ||
      status.phase === "cancelling";

    if (isActivePhase && status.activeSessionId && status.inputDeviceName) {
      if (status.activeSessionId === lastCompletedSessionId) return;
      if (status.phase === "recording" && context.getRecordingCommandState() === null &&
          context.getActiveRecordingSession()?.id !== status.activeSessionId) {
        context.resetTranscriptionRun({ clearCompletedRecordingMetadata: true });
      }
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
      return;
    }


    const activeRecordingSession = context.getActiveRecordingSession();

    if (
      status.lastCompletedSessionId !== null &&
      status.lastCompletedSessionId !== lastCompletedSessionId &&
      (activeRecordingSession === null || status.lastCompletedSessionId === activeRecordingSession.id) &&
      context.getRecordingCommandState() === null
    ) {
      await finalizeCompletedRecording(status, status.lastCompletedSessionId);
      return;
    }

    if (status.phase === "idle" && context.getRecordingCommandState() === null) {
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
    } catch {
      // The shortcut publishes an update after releasing the transcription lock.
    }
  }

  async function finalizeCompletedRecording(status: RecordingStatus, sessionId: string) {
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
      const stoppedRecording = await getCompletedRecording(sessionId);
      if (disposed || (context.getActiveRecordingSession()?.id ?? sessionId) !== sessionId) return;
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
      if (disposed || (context.getActiveRecordingSession()?.id ?? sessionId) !== sessionId) return;
      const detail =
        error instanceof Error ? error.message : "Unable to finalize the completed recording.";
      const summary = summarizeRecordingFailure(detail);

      context.setActiveRecordingSession(null);
      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview: status.limitReached
            ? `The recorder hit the hard time limit, and SpeakeX could not finish loading the completed recording metadata: ${summary} No transcription ran automatically.`
            : `SpeakeX could not finish loading the completed recording metadata: ${summary} No transcription ran automatically.`,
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

  async function beginRecording(livePreview = false) {
    if (!context.getCanStartRecording()) {
      return;
    }

    context.setRecordingCommandState("starting");

    try {
      const session = await startRecording(livePreview);
      context.resetTranscriptionRun({ clearCompletedRecordingMetadata: true });
      context.setActiveRecordingSession(session);
      context.setAppStatus(
        buildActiveRecordingStatus({
          status: buildFallbackRecordingStatus(session, context.resolveRecordingLimitMs()),
          selectedMicrophoneLabel: context.getSelectedMicrophoneLabel(),
          formatDuration: context.formatDuration
        })
      );
    } catch (error) {
      const detail = extractErrorDetail(error, "Unable to start the recorder.");
      if (typeof error === "object" && error !== null && "kind" in error && error.kind === "providerSetup") {
        context.syncIdleStatus(detail);
        void context.refreshProviderReadiness();
        return;
      }
      const summary = summarizeRecordingFailure(detail);

      context.setAppStatus(
        getAppStatusForPhase("error", {
          detail,
          transcriptPreview:
            `Recording could not start: ${summary} Check the selected microphone and try again.`,
          inputLabel: context.getSelectedMicrophoneLabel(),
          recordedAudio: context.getRecordedAudio()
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
        lastCompletedSessionId = cancelled.sessionId;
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
          ? "SpeakeX is finishing local save and cleanup."
          : "SpeakeX is transcribing the recording.",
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
              : `Transcription did not finish. ${manualFailureSummary} You can retry from SpeakeX. ${context.hiddenManualNotificationFailedMessage}`,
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
            `SpeakeX could not finish the recording before starting transcription: ${summary} Retry after confirming the recorder returned to idle.`,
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

  function dispose() {
    disposed = true;
    unlisten?.();
  }

  return {
    loadRecordingDevices,
    dispose,
    beginRecording,
    confirmRecordingAndTranscribe,
    discardRecording,
    initialize,
    startManualTranscription
  };
}
