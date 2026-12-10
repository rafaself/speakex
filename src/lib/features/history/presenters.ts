import type { HistoryTranscriptionSummary } from "$lib/native/history";

import type { HistoryEntryViewModel } from "./types";

export function createHistoryPreview(text: string): string {
  const normalizedText = text.replace(/\s+/gu, " ").trim();

  if (!normalizedText) {
    return "Untitled transcript";
  }

  const characters = Array.from(normalizedText);
  return characters.length > 180 ? `${characters.slice(0, 179).join("").trimEnd()}…` : normalizedText;
}

export function formatCreatedAt(value: string): string {
  const date = new Date(value);

  if (Number.isNaN(date.valueOf())) {
    return value;
  }

  return new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    year: date.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
    hour: "numeric",
    minute: "2-digit"
  }).format(date);
}

export function mapHistoryEntry(entry: HistoryTranscriptionSummary): HistoryEntryViewModel {
  return {
    id: entry.id,
    text: entry.text,
    preview: createHistoryPreview(entry.text),
    createdAt: entry.createdAt,
    providerLabel: [entry.provider, entry.model].filter(Boolean).join(" · ") || "Unknown provider",
    createdAtLabel: formatCreatedAt(entry.createdAt),
    durationLabel: entry.durationMs === null ? "—" : formatHistoryDuration(entry.durationMs),
    languageLabel: entry.language ?? "Auto / unspecified",
    clipboardLabel: entry.copiedToClipboard ? "Copied to clipboard" : "Not copied to clipboard",
    audioLabel: entry.hasAudioFile ? "Audio retained" : "No retained audio",
    hasAudio: entry.hasAudioFile
  };
}

function formatHistoryDuration(durationMs: number): string {
  const totalSeconds = Math.round(durationMs / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;

  if (hours > 0) {
    return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }

  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}
