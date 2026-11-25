import { invoke } from "@tauri-apps/api/core";
import type { ProviderId } from "$lib/settings/schema";

export async function saveProviderApiKey(provider: ProviderId, apiKey: string): Promise<void> {
  await invoke("save_provider_api_key", { provider, apiKey });
}

export async function clearProviderApiKey(provider: ProviderId): Promise<boolean> {
  return invoke<boolean>("clear_provider_api_key", { provider });
}
