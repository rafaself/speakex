import { getAppStatusForPhase } from "$lib/features/recording/app-status";
import type { AppStatus } from "$lib/types/app-shell";

type RecordingDevicesState = "loading" | "ready" | "error";

interface IdleStatusOptions {
  recordingDevicesState: RecordingDevicesState;
  recordingDevicesError: string;
  hasRecordingInput: boolean;
  selectedMicrophoneLabel: string;
  detail?: string;
}

export function buildIdleDetail(options: IdleStatusOptions): string {
  if (options.recordingDevicesState === "loading") {
    return "Loading available microphones before recording becomes available.";
  }

  if (options.recordingDevicesState === "error") {
    return `Unable to load recording inputs: ${options.recordingDevicesError}`;
  }

  if (!options.hasRecordingInput) {
    return "No microphones are available right now.";
  }

  return `Ready to record from ${options.selectedMicrophoneLabel}. Stop keeps the audio file so you can transcribe when you are ready.`;
}

export function buildIdleAppStatus(options: IdleStatusOptions): AppStatus {
  return getAppStatusForPhase("idle", {
    detail: options.detail ?? buildIdleDetail(options),
    transcriptPreview:
      options.recordingDevicesState === "error"
        ? "Microphone loading failed. Retry device loading while recording is unavailable."
        : options.recordingDevicesState === "ready" && !options.hasRecordingInput
          ? "Connect a microphone to start recording."
          : "Start a recording to capture a temporary audio file locally, then transcribe when you are ready.",
    inputLabel: options.selectedMicrophoneLabel,
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  });
}
