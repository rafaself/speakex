import { invoke } from "@tauri-apps/api/core";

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

export async function runCompletedRecordingTranscription(
  sessionId: string
): Promise<RunCompletedRecordingTranscriptionResult> {
  return invoke<RunCompletedRecordingTranscriptionResult>("run_completed_recording_transcription", {
    request: { sessionId }
  });
}

export async function hasCompletedRecordingAudio(
  sessionId: string
): Promise<boolean> {
  return invoke<boolean>("has_completed_recording_audio", {
    request: { sessionId }
  });
}
