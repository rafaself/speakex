export const settingsSections = [
  { id: "transcription", label: "Transcription", description: "Choose how SpeakeX turns recordings into text." },
  { id: "audio-input", label: "Audio input", description: "Choose the microphone SpeakeX uses for recordings." },
  { id: "appearance", label: "Appearance", description: "Customize how SpeakeX looks." },
  { id: "preferences", label: "Preferences", description: "Manage clipboard behavior and what SpeakeX keeps on this device." },
  { id: "shortcuts", label: "Shortcuts", description: "Start and stop recording from anywhere with a global shortcut." },
  { id: "diagnostics", label: "Diagnostics", description: "Review application errors stored on this device." }
] as const;

export type SettingsSectionId = (typeof settingsSections)[number]["id"];

export interface SettingsSearchResult {
  section: SettingsSectionId;
  label: string;
  controlId?: string;
  description?: string;
  keywords?: string;
}

export const settingsControls = {
  provider: {
    section: "transcription", label: "Provider", controlId: "transcription-provider",
    keywords: "local recording only cloud offline"
  },
  model: {
    section: "transcription", label: "Model", controlId: "transcription-model",
    keywords: "Whisper OpenRouter"
  },
  installModel: {
    section: "transcription", label: "Install model", controlId: "install-whisper-model",
    keywords: "download offline local Whisper"
  },
  apiKey: {
    section: "transcription", label: "API key", controlId: "provider-api-key",
    keywords: "Gemini OpenAI OpenRouter credentials"
  },
  language: {
    section: "transcription", label: "Language", controlId: "transcription-language",
    keywords: "auto-detect"
  },
  microphone: {
    section: "audio-input", label: "Microphone", controlId: "recording-microphone",
    keywords: "device system default mic"
  },
  theme: {
    section: "appearance", label: "Theme", controlId: "appearance-theme",
    keywords: "light dark color mode"
  },
  autoCopy: {
    section: "preferences", label: "Auto-copy transcript", controlId: "auto-copy-transcript",
    description: "Copy to clipboard after transcription"
  },
  firstSteps: {
    section: "preferences", label: "First steps", controlId: "open-first-steps",
    description: "Open the guided setup for transcription, microphone, and shortcut", keywords: "onboarding welcome microphone model"
  },
  saveHistory: {
    section: "preferences", label: "Save history", controlId: "save-transcript-history",
    description: "Keep a local record of all transcripts", keywords: "retention storage"
  },
  saveAudio: {
    section: "preferences", label: "Save audio files", controlId: "save-audio-files",
    description: "Keep recorded audio locally after transcription", keywords: "retention storage"
  },
  recordingShortcut: {
    section: "shortcuts", label: "Recording shortcut", controlId: "recording-shortcut",
    keywords: "keyboard hotkey start stop capture global"
  },
  testShortcut: {
    section: "shortcuts", label: "Test shortcut", controlId: "test-recording-shortcut",
    keywords: "keyboard hotkey global"
  },
  externalTranscriptDelivery: {
    section: "shortcuts", label: "Transcript outside SpeakeX", controlId: "external-transcript-delivery",
    keywords: "automatic auto paste clipboard ctrl v dictation live active text field keyboard access"
  }
} as const satisfies Record<string, SettingsSearchResult & { controlId: string }>;

const searchableSettings: SettingsSearchResult[] = [
  ...settingsSections.map(({ id, label, description }) => ({ section: id, label, description })),
  ...Object.values(settingsControls)
];

export function findSettings(query: string): SettingsSearchResult[] {
  const phrase = query.trim().toLowerCase().replace(/\s+/g, " ");
  if (!phrase) return [];

  const words = phrase.split(" ");
  const rank = ({ label, controlId }: SettingsSearchResult) => {
    const normalized = label.toLowerCase();
    if (normalized === phrase) return 3;
    if (normalized.includes(phrase)) return 2;
    return Number(controlId !== undefined);
  };

  return searchableSettings.filter(({ label, description, keywords }) => {
    const searchableText = `${label} ${description ?? ""} ${keywords ?? ""}`.toLowerCase();
    return words.every((word) => searchableText.includes(word));
  }).sort((left, right) => rank(right) - rank(left));
}
