import { invoke } from "@tauri-apps/api/core";

export interface HistoryTranscriptionSummary {
  id: string;
  text: string;
  provider: string;
  model: string | null;
  language: string | null;
  durationMs: number | null;
  copiedToClipboard: boolean;
  hasAudioFile: boolean;
  hasError: boolean;
  createdAt: string;
}

export interface HistoryTranscription {
  id: string;
  text: string;
  provider: string;
  model: string | null;
  language: string | null;
  durationMs: number | null;
  audioPath: string | null;
  audioDeleted: boolean;
  copiedToClipboard: boolean;
  error: string | null;
  createdAt: string;
}

export interface DeleteTranscriptionResult {
  deleted: boolean;
}

export interface ClearHistoryResult {
  deletedCount: number;
}

export async function getHistory(): Promise<HistoryTranscriptionSummary[]> {
  return invoke<HistoryTranscriptionSummary[]>("get_history");
}

export async function getTranscription(id: string): Promise<HistoryTranscription | null> {
  return invoke<HistoryTranscription | null>("get_transcription", { id });
}

export async function getHistoryAudio(id: string, signal: AbortSignal): Promise<Blob> {
  const chunks: ArrayBuffer[] = [];
  let offset = 0;

  while (true) {
    signal.throwIfAborted();
    const response = await invoke<ArrayBuffer | number[]>("get_history_audio", { id, offset });
    signal.throwIfAborted();
    const bytes = Array.isArray(response) ? Uint8Array.from(response).buffer : response;
    if (bytes.byteLength === 0) break;

    chunks.push(bytes);
    offset += bytes.byteLength;
  }

  return new Blob(chunks, { type: "audio/wav" });
}

export async function deleteTranscription(id: string): Promise<DeleteTranscriptionResult> {
  return invoke<DeleteTranscriptionResult>("delete_transcription", { id });
}

export async function clearHistory(): Promise<ClearHistoryResult> {
  return invoke<ClearHistoryResult>("clear_history");
}
