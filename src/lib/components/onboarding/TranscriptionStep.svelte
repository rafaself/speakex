<script lang="ts">
  import { onDestroy } from "svelte";
  import MenuList from "$lib/components/ui/MenuList.svelte";
  import ModelDownloadProgress from "$lib/components/ui/ModelDownloadProgress.svelte";
  import type { SettingsWorkspace } from "$lib/features/settings/workspace";

  export let settings: SettingsWorkspace;

  const { view, actions } = settings;
  let loadedModelStates = false;
  let disposed = false;
  let installed = new Set<string>();

  $: ({ props, recorderSetup, selectedProvider } = $view);
  $: modelId = props.settingsDraft.whisperModel ?? selectedProvider?.defaultModel;
  $: readyModel = recorderSetup.kind === "ready" ? modelId : null;
  $: modelOptions = (selectedProvider?.models ?? []).map(({ id, label, downloadSizeBytes }) => ({
    value: id,
    label: [
      label,
      downloadSizeBytes ? `${Math.round(downloadSizeBytes / 1_000_000)} MB` : null,
      (id === modelId ? readyModel === id : installed.has(id)) ? "Installed" : null
    ].filter(Boolean).join(" · ")
  }));
  $: if (readyModel) installed = new Set([...installed, readyModel]);
  $: if (selectedProvider && !loadedModelStates) {
    loadedModelStates = true;
    void actions.listInstalledWhisperModels().then((models) => {
      if (!disposed) installed = new Set([...installed, ...models]);
    });
  }

  onDestroy(() => { disposed = true; });
</script>

{#if props.providerCatalogError}
  <div class="retry-row">
    <p class="onboarding-error" role="alert">{props.providerCatalogError}</p>
    <button class="ob-button quiet" type="button" onclick={actions.onReloadProviderCatalog}>Try again</button>
  </div>
{:else if selectedProvider}
  <div class="provider-fields">
    <div class="ob-field">
      <label for="onboarding-whisper-model">Whisper model</label>
      <MenuList triggerId="onboarding-whisper-model" label="Whisper model" value={modelId ?? ""}
        options={modelOptions} disabled={props.disableModelSelection} stretch
        onSelect={actions.onUpdateWhisperModel} />
      <p class="ob-note">Audio is transcribed on this device.</p>
    </div>
    <div class="model-status" aria-live="polite">
      {#if props.whisperModelDownload}
        <ModelDownloadProgress download={props.whisperModelDownload} />
      {:else if props.whisperModelStatusDetail}
        <p class="onboarding-error" role="alert">{props.whisperModelStatusDetail}</p>
      {:else if props.whisperModelChecking}
        <p class="ob-note">Checking the selected model…</p>
      {:else if recorderSetup.kind === "ready"}
        <p class="ob-note installed"><span aria-hidden="true">✓</span> Model installed</p>
      {:else if recorderSetup.kind === "install"}
        <p class="ob-note">One-time download · {Math.round(recorderSetup.sizeBytes / 1_000_000)} MB</p>
      {/if}
    </div>
  </div>
{:else if $view.isLoading || $view.providerCatalogLoading}
  <p class="ob-note" role="status">Loading Whisper models…</p>
{/if}

{#if $view.settingsError}
  <p class="onboarding-error" role="alert">{$view.settingsError}</p>
{/if}

<style>
  .provider-fields { display: grid; gap: 0.65rem; }
  .model-status { min-height: 2rem; }
  .installed { color: var(--success); }
  .retry-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
</style>
