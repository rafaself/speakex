import { writable } from "svelte/store";

import { createDefaultAppSettings } from "$lib/settings/schema";

import type {
  AppSection,
  AppStatus,
  RecordedAudioMetadata,
  RecordingInputOption,
  RecordingPhase,
  SettingsDraft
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
    transcriptPreview: "SpeakEx is recording to a temporary local audio file.",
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
      "SpeakEx is transcribing the current recorded audio with the selected provider.",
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
      "SpeakEx could not finish the recording action. Check your microphone selection and try again.",
    inputLabel: "System default microphone",
    durationLabel: "—",
    recordingTiming: null,
    recordedAudio: null
  }
};

const initialAppStatus = appStatusByPhase.idle;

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

function createAppStatusStore() {
  const { subscribe, set } = writable(initialAppStatus);

  return {
    subscribe,
    setStatus: (status: AppStatus) => set(status),
    setPhase: (phase: RecordingPhase) => set(appStatusByPhase[phase]),
    setRecordedAudio: (recordedAudio: RecordedAudioMetadata | null) =>
      set({
        ...initialAppStatus,
        recordedAudio,
        recordingTiming: null
      }),
    reset: () => set(initialAppStatus)
  };
}

const initialSettingsDraft = (): SettingsDraft => createDefaultAppSettings();

export type DraftToggleKey =
  | "autoCopy"
  | "saveAudioFiles"
  | "saveTranscriptionHistory"
  | "pasteAfterShortcutRecording";

function createSettingsDraftStore() {
  const { subscribe, set, update } = writable(initialSettingsDraft());

  return {
    subscribe,
    patch: (value: Partial<SettingsDraft>) => update((draft) => ({ ...draft, ...value })),
    reset: () => set(initialSettingsDraft()),
    toggle: (key: DraftToggleKey) =>
      update((draft) => ({
        ...draft,
        [key]: !draft[key]
      }))
  };
}

export const autoDetectLanguage = { value: "auto", label: "Auto-detect" };

export const cloudLanguageOptions = [
  autoDetectLanguage,
  { value: "en-US", label: "English (US)" },
  { value: "pt-BR", label: "Português (Brasil)" }
];

export const activeSection = writable<AppSection>("recording");
export const appStatus = createAppStatusStore();
export const settingsDraft = createSettingsDraftStore();
