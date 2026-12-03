import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import {
  normalizeAppSettings,
  normalizeStoredAppSettings,
  toStoredAppSettings,
  type AppSettings,
  type ProviderId,
  type TranscriptionProvider,
  type StoredAppSettings
} from "$lib/settings/schema";

export async function loadAppSettings(): Promise<AppSettings> {
  const storedSettings = await invoke<Partial<Record<keyof StoredAppSettings, unknown>>>("load_app_settings");
  return normalizeStoredAppSettings(storedSettings);
}

export async function saveAppSettings(settings: AppSettings): Promise<AppSettings> {
  const normalizedSettings = normalizeAppSettings(settings);
  await invoke("save_app_settings", { settings: toStoredAppSettings(normalizedSettings) });
  return normalizedSettings;
}

export type AutoPastePermission = "native" | "needsPermission" | "requesting" | "ready";

export function getAutoPastePermission(): Promise<AutoPastePermission> {
  return invoke<AutoPastePermission>("get_auto_paste_permission");
}

export function requestAutoPastePermission(): Promise<void> {
  return invoke<void>("request_auto_paste_permission");
}

export function listenForAutoPastePermission(onChange: (permission: AutoPastePermission) => void) {
  return listen<AutoPastePermission>("wayland-paste-permission-changed", (event) => onChange(event.payload));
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
