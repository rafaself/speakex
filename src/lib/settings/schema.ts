export type ProviderId = string;
export type ExternalTranscriptDelivery = "automatic" | "clipboard";

export interface TranscriptionLanguage {
  code: string;
  name: string;
}

export interface TranscriptionProvider {
  id: ProviderId;
  label: string;
  defaultModel: string;
  setup: "apiKey" | "localModel";
  models: { id: string; label: string; downloadSizeBytes?: number }[];
  languageHints?: TranscriptionLanguage[];
}

export interface AppSettings {
  provider: ProviderId | null;
  openRouterModel: string | null;
  whisperModel: string | null;
  defaultLanguage: string;
  whisperLanguage: string;
  shortcut: string | null;
  externalTranscriptDelivery: ExternalTranscriptDelivery;
  autoCopy: boolean;
  saveAudioFiles: boolean;
  saveTranscriptionHistory: boolean;
  selectedMicrophone: string;
}

export function selectedTranscriptionModel(settings: AppSettings): string | null {
  switch (settings.provider) {
    case "openrouter": return settings.openRouterModel;
    case "local-whisper": return settings.whisperModel;
    default: return null;
  }
}

export interface StoredAppSettings {
  transcription_provider: ProviderId | null;
  openrouter_model: string | null;
  whisper_model: string | null;
  default_language: string;
  whisper_language: string;
  shortcut: string | null;
  external_transcript_delivery: ExternalTranscriptDelivery;
  auto_copy: boolean;
  save_audio_files: boolean;
  save_transcription_history: boolean;
  selected_microphone: string;
}

const defaultAppSettings: AppSettings = Object.freeze({
  provider: "local-whisper",
  openRouterModel: null,
  whisperModel: null,
  defaultLanguage: "auto",
  whisperLanguage: "auto",
  shortcut: null,
  externalTranscriptDelivery: "automatic",
  autoCopy: true,
  saveAudioFiles: false,
  saveTranscriptionHistory: false,
  selectedMicrophone: "default"
});

export function createDefaultAppSettings(): AppSettings {
  return { ...defaultAppSettings };
}

export function normalizeAppSettings(value: Partial<Record<keyof AppSettings, unknown>>): AppSettings {
  return {
    provider: normalizeProviderSetting(value.provider),
    openRouterModel: normalizeOptionalStringSetting(value.openRouterModel),
    whisperModel: normalizeOptionalStringSetting(value.whisperModel),
    defaultLanguage: normalizeStringSetting(value.defaultLanguage, defaultAppSettings.defaultLanguage),
    whisperLanguage: normalizeStringSetting(value.whisperLanguage, defaultAppSettings.whisperLanguage),
    shortcut: normalizeOptionalStringSetting(value.shortcut),
    externalTranscriptDelivery: value.externalTranscriptDelivery === undefined ||
      value.externalTranscriptDelivery === "automatic" ? "automatic" : "clipboard",
    autoCopy: normalizeBooleanSetting(value.autoCopy, defaultAppSettings.autoCopy),
    saveAudioFiles: normalizeBooleanSetting(value.saveAudioFiles, defaultAppSettings.saveAudioFiles),
    saveTranscriptionHistory: normalizeBooleanSetting(
      value.saveTranscriptionHistory,
      defaultAppSettings.saveTranscriptionHistory
    ),
    selectedMicrophone: normalizeStringSetting(
      value.selectedMicrophone,
      defaultAppSettings.selectedMicrophone
    )
  };
}

export function normalizeStoredAppSettings(
  value: Partial<Record<keyof StoredAppSettings, unknown>>
): AppSettings {
  return normalizeAppSettings({
    provider: value.transcription_provider,
    openRouterModel: value.openrouter_model,
    whisperModel: value.whisper_model,
    defaultLanguage: value.default_language,
    whisperLanguage: value.whisper_language,
    shortcut: value.shortcut,
    externalTranscriptDelivery: value.external_transcript_delivery,
    autoCopy: value.auto_copy,
    saveAudioFiles: value.save_audio_files,
    saveTranscriptionHistory: value.save_transcription_history,
    selectedMicrophone: value.selected_microphone
  });
}

export function toStoredAppSettings(settings: AppSettings): StoredAppSettings {
  return {
    transcription_provider: settings.provider,
    openrouter_model: settings.openRouterModel,
    whisper_model: settings.whisperModel,
    default_language: settings.defaultLanguage,
    whisper_language: settings.whisperLanguage,
    shortcut: settings.shortcut,
    external_transcript_delivery: settings.externalTranscriptDelivery,
    auto_copy: settings.autoCopy,
    save_audio_files: settings.saveAudioFiles,
    save_transcription_history: settings.saveTranscriptionHistory,
    selected_microphone: settings.selectedMicrophone
  };
}

function normalizeStringSetting(value: unknown, fallback: string): string {
  if (typeof value !== "string") {
    return fallback;
  }

  const normalized = value.trim();

  return normalized.length > 0 ? normalized : fallback;
}

function normalizeOptionalStringSetting(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim();

  return normalized.length > 0 ? normalized : null;
}

function normalizeProviderSetting(value: unknown): ProviderId | null {
  return value === undefined ? defaultAppSettings.provider : normalizeOptionalStringSetting(value);
}

function normalizeBooleanSetting(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export type DraftToggleKey =
  | "autoCopy"
  | "saveAudioFiles"
  | "saveTranscriptionHistory";
