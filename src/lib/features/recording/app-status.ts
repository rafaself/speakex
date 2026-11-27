import type {
  AppStatus,
  RecordingInputOption,
  RecordingPhase
} from "$lib/types/app-shell";

interface RecordingInputDeviceLike {
  name: string;
  label: string;
  isDefault: boolean;
}

const appStatusByPhase: Record<RecordingPhase, AppStatus> = {
  idle: {
    phase: "idle",
    phaseLabel: "Idle",
    headline: "Ready to capture a local recording.",
    detail: "Start recording to capture audio from the current microphone.",
    transcriptTitle: "No recorded audio yet.",
    transcriptPreview: "Start recording to capture audio locally.",
    inputLabel: "System default microphone",
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  },
  recording: {
    phase: "recording",
    phaseLabel: "Recording",
    headline: "Recording is in progress.",
    detail: "Stop the recording when you’re finished or discard it to start over.",
    transcriptTitle: "Live capture in progress…",
    transcriptPreview: "SpeakeX is recording to a temporary local audio file.",
    inputLabel: "System default microphone",
    durationLabel: "Recording…",
    recordingTiming: null,
    recordedAudio: null
  },
  transcribing: {
    phase: "transcribing",
    phaseLabel: "Transcribing",
    headline: "Transcription is running.",
    detail:
      "SpeakeX is transcribing the current recorded audio with the selected provider.",
    transcriptTitle: "Draft transcript incoming…",
    transcriptPreview:
      "Transcription stays separate from recording, and Retry only applies to the current recorded audio file while it is still available.",
    inputLabel: "System default microphone",
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  },
  completed: {
    phase: "completed",
    phaseLabel: "Completed",
    headline: "Recorded audio is ready.",
    detail:
      "Recording finished successfully and the audio file is ready for manual transcription. No transcription ran automatically, and Retry only applies while this file still exists.",
    transcriptTitle: "Recorded audio metadata",
    transcriptPreview: "Review the audio details below, then run transcription.",
    inputLabel: "System default microphone",
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  },
  error: {
    phase: "error",
    phaseLabel: "Error",
    headline: "Recording workflow error.",
    detail: "Recording ran into a problem. Check your microphone selection and try again.",
    transcriptTitle: "Native recording error",
    transcriptPreview:
      "SpeakeX could not finish the recording action. Check your microphone selection and try again.",
    inputLabel: "System default microphone",
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  }
};

export function resolveRecordingInput(
  devices: RecordingInputDeviceLike[],
  preferred: string
): RecordingInputDeviceLike | undefined {
  const savedDevice = preferred === "default" ? undefined : devices.find((device) => device.name === preferred);
  return savedDevice ?? devices.find((device) => device.isDefault) ?? devices[0];
}

export function createRecordingInputOptions(devices: RecordingInputDeviceLike[]): RecordingInputOption[] {
  const options: RecordingInputOption[] = [];
  const knownValues = new Set<string>();

  for (const device of devices) {
    if (knownValues.has(device.name)) {
      continue;
    }

    options.push({
      value: device.name,
      label: device.label
    });
    knownValues.add(device.name);
  }

  return options;
}

export function getAppStatusForPhase(
  phase: RecordingPhase,
  overrides: Partial<Omit<AppStatus, "phase">> = {}
): AppStatus {
  return {
    ...appStatusByPhase[phase],
    ...overrides,
    phase,
    recordingTiming: overrides.recordingTiming ?? appStatusByPhase[phase].recordingTiming,
    recordedAudio: overrides.recordedAudio ?? appStatusByPhase[phase].recordedAudio
  };
}
