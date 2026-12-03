import type { AutoPastePermission } from "$lib/native/settings";

const storageKey = "speakex.first-steps";

interface FirstStepsProgress {
  dismissed: boolean;
  hasTranscript: boolean;
}

export interface FirstStepsOptions {
  hasTranscript: boolean;
  shortcut: string | null;
  canTestShortcut: boolean;
  autoPasteEnabled: boolean;
  autoPastePermission: AutoPastePermission;
  isAutoPasteBusy: boolean;
  onOpenAudioSettings: () => void;
  onOpenShortcutSettings: () => void;
  onEnableAutoPaste: () => void;
  onRequestAutoPastePermission: () => void;
  onDismiss: () => void;
}

export function readFirstSteps(): FirstStepsProgress {
  try {
    const saved = localStorage.getItem(storageKey);
    const progress = saved === null ? null : JSON.parse(saved);
    return { dismissed: progress?.dismissed === true, hasTranscript: progress?.hasTranscript === true };
  } catch {
    return { dismissed: false, hasTranscript: false };
  }
}

export function saveFirstSteps(progress: FirstStepsProgress) {
  try {
    localStorage.setItem(storageKey, JSON.stringify(progress));
  } catch {
    // The checklist can still be used during the current session.
  }
}
