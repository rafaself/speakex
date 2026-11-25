import { invoke } from "@tauri-apps/api/core";

import {
  normalizeStoredAppSettings,
  toStoredAppSettings,
  type AppSettings,
  type AppSettingsStoreKey,
  type TranscriptionProvider,
  type StoredAppSettings
} from "$lib/settings/schema";

export async function loadAppSettings(): Promise<AppSettings> {
  const storedSettings = await invoke<Partial<Record<AppSettingsStoreKey, unknown>>>("load_app_settings");
  const settings = normalizeStoredAppSettings(storedSettings);
  const normalizedStoredSettings = toStoredAppSettings(settings);

  if (storedSettingsNeedInitialization(storedSettings, normalizedStoredSettings)) {
    await persistStoredAppSettings(normalizedStoredSettings);
  }

  return settings;
}

export async function saveAppSettings(settings: AppSettings): Promise<AppSettings> {
  const normalizedStoredSettings = toStoredAppSettings(settings);

  await persistStoredAppSettings(normalizedStoredSettings);

  return normalizeStoredAppSettings(normalizedStoredSettings);
}

async function persistStoredAppSettings(settings: StoredAppSettings): Promise<void> {
  await invoke("save_app_settings", { settings });
}

function storedSettingsNeedInitialization(
  storedSettings: Partial<Record<AppSettingsStoreKey, unknown>>,
  normalizedStoredSettings: StoredAppSettings
): boolean {
  return Object.entries(normalizedStoredSettings).some(
    ([key, value]) => storedSettings[key as AppSettingsStoreKey] !== value
  );
}

export async function listTranscriptionProviders(): Promise<TranscriptionProvider[]> {
  return invoke<TranscriptionProvider[]>("list_transcription_providers");
}
