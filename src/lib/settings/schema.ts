export type ProviderId = string;

export interface TranscriptionProvider {
  id: ProviderId;
  label: string;
  defaultModel: string;
  models: { id: string; label: string }[];
}

export interface AppSettings {
  provider: ProviderId | null;
  openRouterModel: string | null;
  defaultLanguage: string;
  shortcut: string | null;
  pasteAfterShortcutRecording: boolean;
  autoCopy: boolean;
  saveAudioFiles: boolean;
  saveTranscriptionHistory: boolean;
  selectedMicrophone: string;
}

export interface StoredAppSettings {
  transcription_provider: ProviderId | null;
  openrouter_model: string | null;
  default_language: string;
  shortcut: string | null;
  paste_after_shortcut_recording: boolean;
  auto_copy: boolean;
  save_audio_files: boolean;
  save_transcription_history: boolean;
  selected_microphone: string;
}

export const appSettingsStorePath = "settings.json";

export const appSettingsStoreKeys = {
  provider: "transcription_provider",
  openRouterModel: "openrouter_model",
  defaultLanguage: "default_language",
  shortcut: "shortcut",
  pasteAfterShortcutRecording: "paste_after_shortcut_recording",
  autoCopy: "auto_copy",
  saveAudioFiles: "save_audio_files",
  saveTranscriptionHistory: "save_transcription_history",
  selectedMicrophone: "selected_microphone"
} as const;

export type AppSettingsStoreKey = (typeof appSettingsStoreKeys)[keyof typeof appSettingsStoreKeys];

export const appSettingsStoreKeyList = Object.values(appSettingsStoreKeys);

export const defaultAppSettings: AppSettings = Object.freeze({
  provider: null,
  openRouterModel: null,
  defaultLanguage: "auto",
  shortcut: null,
  pasteAfterShortcutRecording: false,
  autoCopy: true,
  saveAudioFiles: false,
  saveTranscriptionHistory: false,
  selectedMicrophone: "default"
});

export function createDefaultAppSettings(): AppSettings {
  return { ...defaultAppSettings };
}

export function normalizeAppSettings(settings: Partial<AppSettings> | null | undefined): AppSettings {
  const value = settings ?? {};

  return {
    provider: normalizeOptionalStringSetting(value.provider),
    openRouterModel: normalizeOptionalStringSetting(value.openRouterModel),
    defaultLanguage: normalizeStringSetting(value.defaultLanguage, defaultAppSettings.defaultLanguage),
    shortcut: normalizeOptionalStringSetting(value.shortcut),
    pasteAfterShortcutRecording: normalizeBooleanSetting(
      value.pasteAfterShortcutRecording,
      defaultAppSettings.pasteAfterShortcutRecording
    ),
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
  settings: Partial<Record<AppSettingsStoreKey, unknown>> | null | undefined
): AppSettings {
  const value = settings ?? {};

  return {
    provider: normalizeOptionalStringSetting(value.transcription_provider),
    openRouterModel: normalizeOptionalStringSetting(value.openrouter_model),
    defaultLanguage: normalizeStringSetting(value.default_language, defaultAppSettings.defaultLanguage),
    shortcut: normalizeOptionalStringSetting(value.shortcut),
    pasteAfterShortcutRecording: normalizeBooleanSetting(
      value.paste_after_shortcut_recording,
      defaultAppSettings.pasteAfterShortcutRecording
    ),
    autoCopy: normalizeBooleanSetting(value.auto_copy, defaultAppSettings.autoCopy),
    saveAudioFiles: normalizeBooleanSetting(value.save_audio_files, defaultAppSettings.saveAudioFiles),
    saveTranscriptionHistory: normalizeBooleanSetting(
      value.save_transcription_history,
      defaultAppSettings.saveTranscriptionHistory
    ),
    selectedMicrophone: normalizeStringSetting(
      value.selected_microphone,
      defaultAppSettings.selectedMicrophone
    )
  };
}

export function toStoredAppSettings(settings: AppSettings): StoredAppSettings {
  const normalized = normalizeAppSettings(settings);

  return {
    transcription_provider: normalized.provider,
    openrouter_model: normalized.openRouterModel,
    default_language: normalized.defaultLanguage,
    shortcut: normalized.shortcut,
    paste_after_shortcut_recording: normalized.pasteAfterShortcutRecording,
    auto_copy: normalized.autoCopy,
    save_audio_files: normalized.saveAudioFiles,
    save_transcription_history: normalized.saveTranscriptionHistory,
    selected_microphone: normalized.selectedMicrophone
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

function normalizeBooleanSetting(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}
