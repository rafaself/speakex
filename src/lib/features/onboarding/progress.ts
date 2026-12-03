const storageKey = "speakex.first-steps";

export type OnboardingStep = 0 | 1 | 2 | 3;

export interface OnboardingProgress {
  step: OnboardingStep;
  hasTranscript: boolean;
  exit: "deferred" | "completed" | null;
}

export function readOnboardingProgress(): OnboardingProgress {
  const initial: OnboardingProgress = { step: 0, hasTranscript: false, exit: null };

  try {
    const saved = localStorage.getItem(storageKey);
    const progress = saved === null ? null : JSON.parse(saved);
    if (!progress) return initial;

    return {
      step: progress.step === 1 || progress.step === 2 || progress.step === 3 ? progress.step : 0,
      hasTranscript: progress.hasTranscript === true,
      exit: progress.exit === "deferred" || progress.exit === "completed" ? progress.exit : null
    };
  } catch {
    return initial;
  }
}

export function saveOnboardingProgress(progress: OnboardingProgress) {
  try {
    localStorage.setItem(storageKey, JSON.stringify(progress));
  } catch {
    // First steps remains usable in the current window.
  }
}
