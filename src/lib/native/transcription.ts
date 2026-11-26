import { invoke } from "@tauri-apps/api/core";
import type { ProviderId } from "$lib/settings/schema";

export interface Transcript {
  text: string;
  provider: string;
  model: string | null;
  language: string | null;
  durationMs: number | null;
}

export interface RunCompletedRecordingTranscriptionResult {
  transcript: Transcript;
  remoteCleanupError: string | null;
  historyId: string | null;
  historySaved: boolean;
  historyError: string | null;
  copiedToClipboard: boolean;
  clipboardError: string | null;
  pastedToActiveInput: boolean;
  pasteError: string | null;
  audioDeleted: boolean;
  audioDeleteError: string | null;
  retainedAudioPath: string | null;
}

export type RecordingSubmission =
  | { kind: "transcribe"; expectedProvider: ProviderId }
  | { kind: "retryLocal" }
  | { kind: "switchProvider"; provider: ProviderId };

export interface CompletedTranscriptionStatus {
  attemptedProvider: ProviderId | null;
  hasAudio: boolean;
  hasResult: boolean;
  canRetryLocalSteps: boolean;
}

export function copyTranscript(text: string): Promise<void> {
  return invoke<void>("copy_transcript", { text });
}

export async function runCompletedRecordingTranscription(
  sessionId: string,
  submission: RecordingSubmission
): Promise<RunCompletedRecordingTranscriptionResult> {
  return invoke<RunCompletedRecordingTranscriptionResult>("run_completed_recording_transcription", {
    request: { sessionId, submission }
  });
}

export async function getCompletedTranscriptionStatus(
  sessionId: string
): Promise<CompletedTranscriptionStatus | null> {
  return invoke<CompletedTranscriptionStatus | null>("get_completed_transcription_status", { sessionId });
}
