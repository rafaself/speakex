<script lang="ts">
  import type { AutoPastePermission, ModelDownloadProgress } from "$lib/native/settings";
  import { settingsControls, type SettingsSectionId } from "$lib/features/settings/navigation";
  import type { Theme } from "$lib/features/settings/theme";
  import ControlButton from "$lib/components/ui/ControlButton.svelte";
  import DownloadProgress from "$lib/components/ui/ModelDownloadProgress.svelte";
  import ExternalTranscriptDeliveryControl from "$lib/components/ui/ExternalTranscriptDelivery.svelte";
  import MenuList from "$lib/components/ui/MenuList.svelte";
  import ProviderApiKeyInput from "$lib/components/ui/ProviderApiKeyInput.svelte";
  import SettingGroup from "$lib/components/ui/SettingGroup.svelte";
  import SettingRow from "$lib/components/ui/SettingRow.svelte";
  import ShortcutKeys from "$lib/components/ui/ShortcutKeys.svelte";
  import ToggleSwitch from "$lib/components/ui/ToggleSwitch.svelte";
  import ShortcutTest from "./ShortcutTest.svelte";
  import {
    captureShortcutFromKeyboardEvent,
    getRecordingShortcutDisplayTokens
  } from "$lib/features/shortcut/presenter";
  import type { RecordingInputOption, SettingsDraft } from "$lib/types/app-shell";
  import { selectedTranscriptionModel, type ProviderId, type TranscriptionProvider } from "$lib/settings/schema";
  import type { DraftToggleKey, ExternalTranscriptDelivery } from "$lib/settings/schema";

  export let section: Exclude<SettingsSectionId, "diagnostics">;
  export let theme: Theme;
  export let onUpdateTheme: (theme: Theme) => void;
  export let onOpenFirstSteps: () => void;
  export let transcriptionProviders: TranscriptionProvider[] = [];
  export let selectedProvider: TranscriptionProvider | undefined = undefined;
  export let providerCatalogError = "";
  export let disableProviderSelection = false;
  export let onUpdateProvider: (provider: ProviderId | null) => void;
  export let onUpdateOpenRouterModel: (model: string) => void;
  export let onUpdateWhisperModel: (model: string) => void;
  export let onInstallWhisperModel: (model: string, sizeBytes: number) => void;
  export let whisperModelDownload: ModelDownloadProgress | null = null;
  export let whisperModelStatusDetail = "";
  export let whisperModelChecking = false;
  export let providerApiKeyDraft = "";
  export let onEditProviderApiKey: (value: string) => void;
  export let recordingShortcutDraft = "";
  export let onEditRecordingShortcut: (value: string) => void;
  export let settingsDraft: SettingsDraft;
  export let selectedMicrophoneValue = "default";
  export let recordingInputOptions: RecordingInputOption[] = [];
  export let languageOptions: Array<{ value: string; label: string }> = [];
  export let selectedLanguage = "auto";
  export let providerReady = false;
  export let providerApiKeyStatusMessage = "";
  export let recordingDevicesStatusMessage = "";
  export let isProviderSetupBusy = false;
  export let providerApiKeyPrimaryActionLabel = "Save key";
  export let canRemoveProviderApiKey = false;
  export let recordingShortcutStatusMessage = "";
  export let autoPastePermission: AutoPastePermission | null = null;
  export let isAutoPasteBusy = false;
  export let canTestRecordingShortcut = false;
  export let usesDesktopShortcutSetup = false;
  export let isRecordingShortcutBusy = false;
  export let recordingShortcutPrimaryActionLabel = "Save and activate";
  export let canSubmitRecordingShortcut = false;
  export let canReapplyRecordingShortcut = false;
  export let canClearRecordingShortcut = false;
  export let onSubmitProviderApiKey: () => void;
  export let onRemoveProviderApiKey: () => void;
  export let onUpdateMicrophone: (value: string) => void;
  export let onUpdateLanguage: (value: string) => void;
  export let onToggleSetting: (key: DraftToggleKey) => void;
  export let onUpdateExternalTranscriptDelivery: (value: ExternalTranscriptDelivery) => void;
  export let onRequestAutoPastePermission: () => void;
  export let onSubmitRecordingShortcut: () => void;
  export let onReapplyRecordingShortcut: () => void;
  export let onClearRecordingShortcut: () => void;

  const themeOptions = [
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" }
  ];
  const preferences = [
    { control: settingsControls.autoCopy, key: "autoCopy" },
    { control: settingsControls.saveHistory, key: "saveTranscriptionHistory" },
    { control: settingsControls.saveAudio, key: "saveAudioFiles" }
  ] as const;

  $: providerOptions = [
    { value: "", label: "Local recording only" },
    ...transcriptionProviders.map(({ id, label }) => ({ value: id, label }))
  ];
  $: selectedModelId = selectedTranscriptionModel(settingsDraft) ?? selectedProvider?.defaultModel;
  $: selectedModel = selectedProvider?.models.find((model) => model.id === selectedModelId);
  $: modelOptions = selectedProvider?.models.map(({ id, label }) => ({ value: id, label })) ?? [];
  $: recordingShortcutTokens = getRecordingShortcutDisplayTokens(recordingShortcutDraft);
  $: recordingShortcutHelperMessage =
    recordingShortcutCaptureFeedback !== ""
      ? recordingShortcutCaptureFeedback
      : isCapturingRecordingShortcut
        ? "Press the full combination. Include a modifier or use a function key."
        : usesDesktopShortcutSetup
          ? "Your desktop manages the system-wide shortcut."
          : canSubmitRecordingShortcut && recordingShortcutTokens.length > 0
            ? "Save the captured combination to activate it."
            : "";

  let isCapturingRecordingShortcut = false;
  let isTestingShortcut = false;
  let recordingShortcutCaptureFeedback = "";

  function handleRecordingShortcutFocus() {
    isCapturingRecordingShortcut = true;
    recordingShortcutCaptureFeedback = "";
  }

  function handleRecordingShortcutBlur() {
    isCapturingRecordingShortcut = false;
    recordingShortcutCaptureFeedback = "";
  }

  function handleRecordingShortcutKeydown(event: KeyboardEvent) {
    if (event.key === "Tab" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      return;
    }

    event.preventDefault();

    const result = captureShortcutFromKeyboardEvent(event);

    if (result.kind === "shortcut") {
      onEditRecordingShortcut(result.value);
      recordingShortcutCaptureFeedback = "";
      return;
    }

    if (result.kind === "incomplete" || result.kind === "invalid") {
      recordingShortcutCaptureFeedback = result.message;
    }
  }
</script>

{#if section === "transcription"}
  <SettingGroup title="Engine">
    <SettingRow
      label={settingsControls.provider.label}
      controlId={settingsControls.provider.controlId}
      description="Use local Whisper, a cloud provider, or local recording only."
    >
      <MenuList
        triggerId={settingsControls.provider.controlId}
        label={settingsControls.provider.label}
        value={settingsDraft.provider ?? ""}
        options={providerOptions}
        disabled={disableProviderSelection || transcriptionProviders.length === 0}
        onSelect={(value) => onUpdateProvider(transcriptionProviders.find((provider) => provider.id === value)?.id ?? null)}
      />
      {#if providerCatalogError}
        <p class="status-copy" role="status">{providerCatalogError}</p>
      {/if}
    </SettingRow>

    {#if selectedProvider}
      {#if selectedProvider.models.length > 0}
        <SettingRow
          label={settingsControls.model.label}
          controlId={settingsControls.model.controlId}
          description={`Choose a model for ${selectedProvider.label}.`}
        >
          <MenuList
            triggerId={settingsControls.model.controlId}
            label={settingsControls.model.label}
            value={selectedModelId ?? ""}
            options={modelOptions}
            disabled={whisperModelDownload !== null}
            onSelect={selectedProvider.setup === "localModel" ? onUpdateWhisperModel : onUpdateOpenRouterModel}
          />
        </SettingRow>
      {:else}
        <SettingRow label={settingsControls.model.label}>
          <p class="status-copy">{selectedProvider.defaultModel}</p>
        </SettingRow>
      {/if}

      {#if selectedProvider.setup === "localModel"}
        <SettingRow
          label="Offline model"
          description="Audio stays on this device. Once installed, this model works offline."
          stacked={whisperModelDownload !== null}
        >
          {#if whisperModelDownload}
            <DownloadProgress download={whisperModelDownload} />
          {:else if whisperModelChecking}
            <p class="status-copy" role="status">Checking the installed model…</p>
          {:else if providerReady}
            <p class="status-copy status-ok" role="status">Model installed</p>
          {:else if selectedModel?.downloadSizeBytes}
            {@const model = selectedModel}
            {@const sizeBytes = selectedModel.downloadSizeBytes}
            <ControlButton
              id={settingsControls.installModel.controlId}
              variant="primary"
              disabled={isProviderSetupBusy}
              on:click={() => onInstallWhisperModel(model.id, sizeBytes)}
            >
              Install model ({Math.round(sizeBytes / 1_000_000)} MB)
            </ControlButton>
          {/if}
          {#if whisperModelStatusDetail}
            <p class="status-copy" role="status">{whisperModelStatusDetail}</p>
          {/if}
        </SettingRow>
      {:else}
        <SettingRow
          label={`${selectedProvider.label} API key`}
          controlId={settingsControls.apiKey.controlId}
          description="SpeakeX stores this key in your system keychain."
          stacked
        >
          <ProviderApiKeyInput
            id={settingsControls.apiKey.controlId}
            providerLabel={selectedProvider.label}
            value={providerApiKeyDraft}
            saved={providerReady}
            onEdit={onEditProviderApiKey}
          />
          <div class="action-bar">
            <ControlButton
              on:click={onRemoveProviderApiKey}
              disabled={!canRemoveProviderApiKey}
            >
              Remove saved key
            </ControlButton>
            <ControlButton
              variant="primary"
              on:click={onSubmitProviderApiKey}
              disabled={isProviderSetupBusy || providerApiKeyDraft.trim().length === 0}
            >
              {providerApiKeyPrimaryActionLabel}
            </ControlButton>
          </div>
          {#if providerApiKeyStatusMessage}
            <p class:status-ok={providerReady} class="status-copy">{providerApiKeyStatusMessage}</p>
          {/if}
        </SettingRow>
      {/if}
    {/if}
  </SettingGroup>

  <SettingGroup title="Recognition">
    <SettingRow
      label={settingsControls.language.label}
      controlId={settingsControls.language.controlId}
      description="Set the language of your recordings or let the provider detect it."
    >
      <MenuList
        triggerId={settingsControls.language.controlId}
        label={settingsControls.language.label}
        value={selectedLanguage}
        options={languageOptions}
        onSelect={onUpdateLanguage}
      />
    </SettingRow>
  </SettingGroup>
{:else if section === "audio-input"}
  <SettingRow
    label={settingsControls.microphone.label}
    controlId={recordingInputOptions.length > 0 ? settingsControls.microphone.controlId : undefined}
    description="Pick a specific input or follow your system default."
  >
    {#if recordingInputOptions.length > 0}
      <MenuList
        triggerId={settingsControls.microphone.controlId}
        label={settingsControls.microphone.label}
        value={selectedMicrophoneValue}
        options={recordingInputOptions}
        onSelect={onUpdateMicrophone}
      />
    {/if}
    {#if recordingDevicesStatusMessage}
      <p class="status-copy">{recordingDevicesStatusMessage}</p>
    {/if}
  </SettingRow>
{:else if section === "appearance"}
  <SettingRow label={settingsControls.theme.label} controlId={settingsControls.theme.controlId}>
    <MenuList
      triggerId={settingsControls.theme.controlId}
      label={settingsControls.theme.label}
      value={theme}
      options={themeOptions}
      onSelect={(value) => onUpdateTheme(value === "light" ? "light" : "dark")}
    />
  </SettingRow>
{:else if section === "preferences"}
  <SettingGroup title="Clipboard and storage">
    {#each preferences as { control, key } (key)}
      <SettingRow label={control.label} controlId={control.controlId} description={control.description}>
        <ToggleSwitch
          id={control.controlId}
          label={control.label}
          descriptionId={`${control.controlId}-description`}
          checked={settingsDraft[key]}
          onChange={() => onToggleSetting(key)}
        />
      </SettingRow>
    {/each}
  </SettingGroup>

  <SettingGroup title="Setup">
    <SettingRow label={settingsControls.firstSteps.label} description={settingsControls.firstSteps.description}>
      <ControlButton id={settingsControls.firstSteps.controlId} on:click={onOpenFirstSteps}>
        Open First steps
      </ControlButton>
    </SettingRow>
  </SettingGroup>
{:else}
  <SettingGroup title="Recording">
    <SettingRow
      label={settingsControls.recordingShortcut.label}
      controlId={settingsControls.recordingShortcut.controlId}
      description="Press it again to stop recording."
    >
      <button
        id={settingsControls.recordingShortcut.controlId}
        class:capturing={isCapturingRecordingShortcut}
        class:unassigned={recordingShortcutTokens.length === 0}
        class="shortcut-capture"
        type="button"
        aria-label={settingsControls.recordingShortcut.label}
        aria-describedby="recording-shortcut-helper recording-shortcut-status"
        disabled={isRecordingShortcutBusy}
        on:focus={handleRecordingShortcutFocus}
        on:blur={handleRecordingShortcutBlur}
        on:keydown={handleRecordingShortcutKeydown}
      >
        {#if recordingShortcutTokens.length > 0}
          <ShortcutKeys tokens={recordingShortcutTokens} />
        {:else}
          <span>Set shortcut</span>
        {/if}
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="m10.3 3.1 2.6 2.6M3 13l.7-3.3 7.1-7.1a1.3 1.3 0 0 1 1.8 0l.8.8a1.3 1.3 0 0 1 0 1.8l-7.1 7.1z" />
        </svg>
      </button>
      <div slot="help">
        <p
          id="recording-shortcut-helper"
          class:status-error={recordingShortcutCaptureFeedback !== ""}
          class="status-copy"
          aria-live="polite"
        >
          {recordingShortcutHelperMessage}
        </p>
        <p id="recording-shortcut-status" class="status-copy" aria-live="polite">{recordingShortcutStatusMessage}</p>
      </div>
    </SettingRow>

    <div class="shortcut-actions">
      <div class="action-bar">
        {#if !usesDesktopShortcutSetup}
          <ControlButton
            on:click={onReapplyRecordingShortcut}
            disabled={!canReapplyRecordingShortcut || isTestingShortcut}
          >
            Apply saved shortcut
          </ControlButton>
        {/if}
        <ControlButton
          on:click={onClearRecordingShortcut}
          disabled={!canClearRecordingShortcut || isTestingShortcut}
        >
          Remove shortcut
        </ControlButton>
        <ControlButton
          variant="primary"
          on:click={onSubmitRecordingShortcut}
          disabled={!canSubmitRecordingShortcut || isTestingShortcut}
        >
          {recordingShortcutPrimaryActionLabel}
        </ControlButton>
      </div>
      <ShortcutTest
        triggerId={settingsControls.testShortcut.controlId}
        enabled={canTestRecordingShortcut}
        bind:waiting={isTestingShortcut}
      />
    </div>
  </SettingGroup>

  <SettingGroup title="Dictation">
    <ExternalTranscriptDeliveryControl
      triggerId={settingsControls.externalTranscriptDelivery.controlId}
      divider
      value={settingsDraft.externalTranscriptDelivery}
      permission={autoPastePermission}
      busy={isAutoPasteBusy}
      onSelect={onUpdateExternalTranscriptDelivery}
      onRequestPermission={onRequestAutoPastePermission}
    />
  </SettingGroup>
{/if}

<style>
  .status-copy {
    margin: 0;
    color: var(--muted);
    font-size: 0.83rem;
    line-height: 1.45;
  }

  .status-copy:not(:first-child),
  .status-copy[id] {
    margin-top: 0.45rem;
  }

  .status-copy:empty {
    margin: 0;
  }

  .status-copy.status-ok {
    color: var(--success);
  }

  .status-copy.status-error {
    color: var(--danger);
  }

  .action-bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
    min-width: 0;
  }

  .action-bar:not(:first-child),
  .action-bar + :global(.shortcut-test) {
    margin-top: 0.65rem;
  }

  .shortcut-actions {
    padding-block-end: 0.1rem;
  }

  .shortcut-capture {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    min-height: var(--control-height);
    max-width: 100%;
    padding: 0.15rem 0.55rem;
    border: 1px solid transparent;
    border-radius: var(--control-radius);
    text-align: start;
    font-size: 0.875rem;
  }

  .shortcut-capture svg {
    flex: none;
    color: var(--muted);
  }

  .shortcut-capture.unassigned {
    border-color: var(--control-border);
    background: var(--control-surface);
  }

  .shortcut-capture:hover:not(:disabled),
  .shortcut-capture.capturing {
    background: var(--control-hover);
  }

  .shortcut-capture:disabled {
    opacity: 0.5;
  }
</style>
