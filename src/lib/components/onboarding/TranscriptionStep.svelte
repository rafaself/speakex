<script lang="ts">
  import { onDestroy } from "svelte";
  import { slide } from "svelte/transition";
  import ModelDownloadProgress from "$lib/components/ui/ModelDownloadProgress.svelte";
  import ProviderApiKeyInput from "$lib/components/ui/ProviderApiKeyInput.svelte";
  import type { SettingsWorkspace } from "$lib/features/settings/workspace";
  import { selectedTranscriptionModel, type ProviderId } from "$lib/settings/schema";
  import { disclosureMotion } from "./motion";

  export let settings: SettingsWorkspace;
  export let lastCloud: ProviderId | null;

  const { view, actions } = settings;
  let loadedModelStates = false;
  let disposed = false;
  let installed = new Set<string>();

  $: ({ props, recorderSetup, selectedProvider } = $view);
  $: local = props.transcriptionProviders.find(({ setup }) => setup === "localModel");
  $: cloud = props.transcriptionProviders.filter(({ setup }) => setup === "apiKey");
  $: cloudSelection = selectedProvider?.setup === "apiKey";
  $: modelId = selectedTranscriptionModel(props.settingsDraft) ?? selectedProvider?.defaultModel;
  $: readyModel = selectedProvider?.setup === "localModel" && recorderSetup.kind === "ready" ? modelId : null;
  $: if (readyModel) installed = new Set([...installed, readyModel]);
  $: if (local && !cloudSelection && !loadedModelStates) {
    loadedModelStates = true;
    void actions.listInstalledWhisperModels().then((models) => {
      if (!disposed) installed = new Set([...installed, ...models]);
    });
  }

  function chooseCloud(provider: ProviderId | undefined) {
    if (!provider) return;
    actions.onUpdateProvider(provider);
  }

  onDestroy(() => { disposed = true; });
</script>

<fieldset class="methods" disabled={props.disableProviderSelection}>
  <legend class="sr-only">Transcription method</legend>
  <label class="method">
    <span class="method-icon" aria-hidden="true">
      <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>
      </svg>
    </span>
    <span><strong>On-device transcription</strong><small>Whisper · Works offline</small></span>
    <input name="transcription-method" type="radio" checked={selectedProvider?.setup === "localModel"}
      disabled={!local} onchange={() => actions.onUpdateProvider(local?.id ?? null)} />
  </label>
  <label class="method">
    <span class="method-icon" aria-hidden="true">
      <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
        <path d="M6.5 18a4.5 4.5 0 1 1 1.2-8.84 6 6 0 0 1 11.36 2.15A3.4 3.4 0 0 1 18 18Z"/>
      </svg>
    </span>
    <span><strong>Cloud transcription</strong><small>Connect a provider with your API key</small></span>
    <input name="transcription-method" type="radio" checked={cloudSelection} disabled={cloud.length === 0}
      onchange={() => chooseCloud(cloud.find(({ id }) => id === lastCloud)?.id ?? cloud[0]?.id)} />
  </label>
</fieldset>

{#if props.providerCatalogError}
  <div class="retry-row">
    <p class="onboarding-error" role="alert">{props.providerCatalogError}</p>
    <button class="ob-button quiet" type="button" onclick={actions.onReloadProviderCatalog}>Try again</button>
  </div>
{:else if selectedProvider}
  {#key cloudSelection}
    <div class="provider-fields" in:slide={disclosureMotion()} out:slide={disclosureMotion()}
      onoutrostart={(event) => (event.currentTarget as HTMLElement).setAttribute("aria-hidden", "true")}>
      {#if cloudSelection}
        {@const providerLabel = selectedProvider.label}
        <div class="cloud-fields">
          <div class="ob-field">
            <label for="onboarding-provider">Provider</label>
            <select id="onboarding-provider" value={selectedProvider.id} disabled={props.disableProviderSelection}
              onchange={(event) => chooseCloud(cloud.find(({ id }) => id === event.currentTarget.value)?.id)}>
              {#each cloud as provider (provider.id)}
                <option value={provider.id}>{provider.label}</option>
              {/each}
            </select>
          </div>
          <div class="ob-field">
            {#if selectedProvider.models.length}
              <label for="onboarding-model">Model</label>
              <select id="onboarding-model" value={modelId} disabled={props.disableProviderSelection}
                onchange={(event) => actions.onUpdateOpenRouterModel(event.currentTarget.value)}>
                {#each selectedProvider.models as model (model.id)}
                  <option value={model.id}>{model.label}</option>
                {/each}
              </select>
            {:else}
              <span class="ob-label">Model</span>
              <div class="fixed-model">{selectedProvider.defaultModel}</div>
            {/if}
          </div>
        </div>
        <div class="ob-field">
          <label for="onboarding-api-key">{providerLabel} API key</label>
          <ProviderApiKeyInput id="onboarding-api-key" {providerLabel} value={props.providerApiKeyDraft}
            saved={props.providerReady} disabled={props.isProviderSetupBusy} onEdit={actions.onEditProviderApiKey} />
          <p class="ob-note" aria-live="polite">
            {props.providerApiKeyStatusMessage || (props.providerReady
              ? "API key saved. Try a recording to check the connection."
              : "Stored in your system keychain. Recordings are sent to this provider for transcription.")}
          </p>
        </div>
      {:else}
        <div class="ob-field">
          <label for="onboarding-whisper-model">Whisper model</label>
          <select id="onboarding-whisper-model" value={modelId} disabled={props.disableProviderSelection}
            onchange={(event) => actions.onUpdateWhisperModel(event.currentTarget.value)}>
            {#each selectedProvider.models as model (model.id)}
              <option value={model.id}>{model.label}{model.downloadSizeBytes ? ` · ${Math.round(model.downloadSizeBytes / 1_000_000)} MB` : ""}{(model.id === modelId ? readyModel === model.id : installed.has(model.id)) ? " · Installed" : ""}</option>
            {/each}
          </select>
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
      {/if}
    </div>
  {/key}
{:else if $view.isLoading || props.transcriptionProviders.length === 0}
  <p class="ob-note" role="status">Loading transcription options…</p>
{/if}

{#if $view.settingsError}
  <p class="onboarding-error" role="alert">{$view.settingsError}</p>
{/if}

<style>
  .methods { border: 0; padding: 0; margin: 0; display: grid; gap: 0.45rem; }
  .method {
    display: grid;
    grid-template-columns: 1.35rem minmax(0, 1fr) 1rem;
    gap: 0.7rem;
    align-items: center;
    min-height: 3.55rem;
    box-sizing: border-box;
    padding: 0.6rem 0.8rem;
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 0.65rem;
    cursor: pointer;
    transition: background-color var(--ob-fast), border-color var(--ob-fast);
  }
  .method:hover { background: var(--surface); }
  .method:has(input:checked) { background: var(--surface); border-color: var(--field-border); }
  .method:has(input:focus-visible) { outline: 2px solid var(--focus); outline-offset: 2px; }
  .method:has(input:disabled), .methods:disabled .method { cursor: default; }
  .method strong, .method small { display: block; overflow-wrap: anywhere; }
  .method strong { font-size: 0.875rem; font-weight: 600; }
  .method small { color: var(--muted); font-size: 0.75rem; margin-top: 0.15rem; }
  .method-icon { display: flex; color: var(--muted); transition: color var(--ob-fast); }
  .method:has(input:checked) .method-icon { color: var(--ink); }
  .method input { accent-color: var(--ink); width: 0.95rem; height: 0.95rem; margin: 0; }
  .method input:focus-visible { outline: none; }
  .provider-fields { display: grid; gap: 0.65rem; }
  .cloud-fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.65rem; }
  .fixed-model {
    display: flex;
    align-items: center;
    min-height: 2.35rem;
    color: var(--muted);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .model-status { min-height: 2rem; }
  .installed { color: var(--success); }
  .retry-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
  @media (max-height: 655px) { .method { min-height: 3.2rem; padding-block: 0.5rem; } }
  @media (max-width: 390px) { .cloud-fields { grid-template-columns: minmax(0, 1fr); } }
</style>
