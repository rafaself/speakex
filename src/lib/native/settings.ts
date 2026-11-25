import { Channel, invoke } from "@tauri-apps/api/core";

import {
  normalizeStoredAppSettings,
  toStoredAppSettings,
  type AppSettings,
  type AppSettingsStoreKey,
  type ProviderId,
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

export type ProviderReadiness = "ready" | "missingApiKey" | "missingLocalModel";

export async function getTranscriptionProviderReadiness(
  provider: ProviderId,
  model: string | null = null
): Promise<ProviderReadiness> {
  return invoke<ProviderReadiness>("get_transcription_provider_readiness", { provider, model });
}

export interface ModelDownloadProgress {
  downloadedBytes: number;
  totalBytes: number;
}

export async function installWhisperModel(
  model: string,
  onProgress: (progress: ModelDownloadProgress) => void
): Promise<void> {
  const progress = new Channel<ModelDownloadProgress>(onProgress);
  await invoke("install_whisper_model", { model, progress });
}
