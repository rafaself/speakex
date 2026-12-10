import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface RecordingInputDevice {
  name: string;
  label: string;
  isDefault: boolean;
}

export interface ActiveRecordingSession {
  id: string;
  inputDeviceName: string;
  maxDurationMs: number;
}

export type RecordingLimitReason = "duration" | "fileSize";

export interface RecordingStatus {
  phase: "idle" | "starting" | "recording" | "stopping" | "cancelling";
  activeSessionId: string | null;
  inputDeviceName: string | null;
  elapsedMs: number | null;
  inputPeak: number | null;
  remainingMs: number | null;
  maxDurationMs: number;
  limitReached: boolean;
  limitReason: RecordingLimitReason | null;
  lastCompletedSessionId: string | null;
}

export interface RecordedAudioInput {
  path: string;
  mimeType: string;
  durationMs: number | null;
}

export interface StoppedRecording {
  sessionId: string;
  audioInput: RecordedAudioInput;
  inputDeviceName: string;
  sampleRateHz: number;
  channels: number;
  fileSizeBytes: number;
  maxDurationMs: number;
  limitReached: boolean;
  limitReason: RecordingLimitReason | null;
}

export interface CancelledRecording {
  sessionId: string;
  deletedAudioPath: string | null;
}

export async function listRecordingInputDevices(): Promise<RecordingInputDevice[]> {
  return invoke<RecordingInputDevice[]>("list_recording_input_devices");
}

export async function startRecording(livePreview = false): Promise<ActiveRecordingSession> {
  return invoke<ActiveRecordingSession>("start_recording", { livePreview });
}

export async function getRecordingStatus(): Promise<RecordingStatus> {
  return invoke<RecordingStatus>("get_recording_status");
}

export interface LivePreviewUpdate {
  sessionId: string;
  update:
    | { kind: "draft"; stable: string; tail: string }
    | { kind: "phrase"; text: string }
    | { kind: "paused" };
}

export interface ShortcutHistoryWarning {
  sessionId: string;
  title: string;
  body: string;
}

export type RecordingUpdate =
  | { kind: "status"; value: RecordingStatus }
  | { kind: "livePreview"; value: LivePreviewUpdate }
  | { kind: "historyChanged" }
  | { kind: "shortcutHistoryWarning"; value: ShortcutHistoryWarning }
  | { kind: "inputDevices"; value: RecordingInputDevice[] }
  | { kind: "inputDevicesError" | "captureError" | "shortcutTranscriptionFinished"; value: string };

export function listenForRecordingUpdates(onUpdate: (update: RecordingUpdate) => void) {
  return listen<RecordingUpdate>("recording-updated", (event) => onUpdate(event.payload));
}

export function setRecordingMeterEnabled(enabled: boolean): Promise<void> {
  return invoke<void>("set_recording_meter_enabled", { enabled });
}

export function getCompletedRecording(sessionId: string): Promise<StoppedRecording> {
  return invoke<StoppedRecording>("get_completed_recording", { sessionId });
}

export async function stopRecording(): Promise<StoppedRecording> {
  return invoke<StoppedRecording>("stop_recording");
}

export async function cancelRecording(): Promise<CancelledRecording> {
  return invoke<CancelledRecording>("cancel_recording");
}

export async function discardCompletedRecording(sessionId: string): Promise<CancelledRecording> {
  return invoke<CancelledRecording>("discard_completed_recording", { sessionId });
}
