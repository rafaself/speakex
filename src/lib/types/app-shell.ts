import type { AppSettings, ProviderId } from "$lib/settings/schema";
import type { RecordingLimitReason } from "$lib/native/recording";

export type AppSection = "recording" | "history" | "settings";

export type RecordingPhase = "idle" | "recording" | "transcribing" | "completed" | "error";

export interface RecordingTiming {
  elapsedMs: number | null;
  remainingMs: number | null;
  maxDurationMs: number | null;
  limitReached: boolean;
}

export interface RecordedAudioMetadata {
  sessionId: string;
  path: string;
  mimeType: string;
  durationMs: number | null;
  inputDeviceName: string;
  sampleRateHz: number;
  channels: number;
  fileSizeBytes: number;
  limitReached: boolean;
  limitReason: RecordingLimitReason | null;
  maxDurationMs: number;
}

export interface AppStatus {
  phase: RecordingPhase;
  phaseLabel: string;
  headline: string;
  detail: string;
  transcriptTitle: string;
  transcriptPreview: string;
  inputLabel: string;
  durationLabel: string;
  recordingTiming: RecordingTiming | null;
  recordedAudio: RecordedAudioMetadata | null;
}

export interface RecordingInputOption {
  value: string;
  label: string;
}

export type ProviderReadinessState = "loading" | "present" | "missing" | "error";

export type ProviderSetupActionState = "idle" | "checking" | "error";

export type SettingsDraft = AppSettings;

export type { ProviderId };
