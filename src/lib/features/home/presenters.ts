import type { RecordingShortcutStatus } from "$lib/native/shortcut";
import { defaultRecordingShortcut, formatRecordingShortcutForText } from "$lib/features/shortcut/presenter";
import type { TranscriptionLanguage } from "$lib/settings/schema";

export type ShortcutActionState =
  | "idle"
  | "loading"
  | "applying"
  | "reapplying"
  | "clearing"
  | "error";

interface LanguageOption {
  value: string;
  label: string;
}

export function buildWhisperLanguageOptions(languages: TranscriptionLanguage[]): LanguageOption[] {
  return languages
    .map(({ code, name }) => ({
      value: code,
      label: name.replace(/\b[a-z]/gu, (letter) => letter.toUpperCase())
    }))
    .sort((left, right) => left.label.localeCompare(right.label, "en"));
}

export function buildRecordingShortcutStatusMessage(
  actionState: ShortcutActionState,
  status: RecordingShortcutStatus | null,
  savedShortcut: string | null,
  errorMessage: string
): string {
  if (actionState === "loading") {
    return "Checking the current recording shortcut status…";
  }

  if (actionState === "applying") {
    return "Checking and activating the recording shortcut…";
  }

  if (actionState === "reapplying") {
    return "Trying the saved shortcut again…";
  }

  if (actionState === "clearing") {
    return "Clearing the saved shortcut and unregistering it from the current runtime…";
  }

  if (actionState === "error") {
    return errorMessage || "Unable to update the recording shortcut.";
  }

  if (status === null) {
    return "Recording shortcut status is unavailable right now.";
  }

  if (status.backend === "waylandPortal") {
    switch (status.state) {
      case "registering": return "Waiting for the desktop shortcut setup…";
      case "setupRequired": return status.detail ?? "Setup required. Enable the shortcut to assign it in your desktop settings.";
      case "active": return [`Global shortcut active · ${status.activeShortcut}`, status.detail].filter(Boolean).join(". ");
    }
  }

  if (status.state === "active") {
    const activeShortcut =
      formatRecordingShortcutForText(status.activeShortcut ?? status.requestedShortcut) ??
      "the current shortcut";

    if (status.source === "default") {
      return `No saved shortcut exists, so SpeakeX is using the default ${activeShortcut} to start or stop recording.`;
    }

    if (status.source === "saved") {
      return `The saved shortcut ${activeShortcut} is active and will start or stop recording.`;
    }

    return `The shortcut ${activeShortcut} is active in the current runtime and will start or stop recording.`;
  }

  if (status.state === "invalid") {
    return status.detail ?? "The saved recording shortcut could not be parsed.";
  }

  if (status.state === "unavailable") {
    return (
      status.detail ??
      "The requested recording shortcut could not be registered, likely because another app or the system already uses it."
    );
  }

  if (savedShortcut === null) {
    const defaultShortcut = formatRecordingShortcutForText(defaultRecordingShortcut) ?? "Ctrl + Alt + A";
    return `No shortcut override is saved. Startup still tries the default ${defaultShortcut} when no saved shortcut exists.`;
  }

  return "The saved recording shortcut is not active right now.";
}

export function formatDuration(durationMs: number | null): string {
  if (durationMs === null || durationMs < 0) {
    return "—";
  }

  const totalSeconds = Math.round(durationMs / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;

  if (hours > 0) {
    return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }

  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

export function formatFileName(path: string): string {
  return path.split(/[/\\]/u).pop() ?? path;
}

export function resolveLanguageOptionLabel(
  languageCode: string | null | undefined,
  languageOptions: LanguageOption[]
): string | null {
  if (!languageCode || languageCode === "Auto / unspecified" || languageCode === "auto") {
    return null;
  }

  return languageOptions.find((option) => option.value === languageCode)?.label ?? languageCode;
}
