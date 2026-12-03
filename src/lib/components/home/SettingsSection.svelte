<script lang="ts">
  import type { AutoPastePermission, ModelDownloadProgress } from "$lib/native/settings";
  import { settingsControls, type SettingsSectionId } from "$lib/features/settings/navigation";
  import type { Theme } from "$lib/features/settings/theme";
  import MenuList from "$lib/components/ui/MenuList.svelte";
  import ProviderApiKeyInput from "$lib/components/ui/ProviderApiKeyInput.svelte";
  import ShortcutTest from "./ShortcutTest.svelte";
  import {
    captureShortcutFromKeyboardEvent,
    getRecordingShortcutDisplayTokens
  } from "$lib/features/shortcut/presenter";
  import type { RecordingInputOption, SettingsDraft } from "$lib/types/app-shell";
  import { selectedTranscriptionModel, type ProviderId, type TranscriptionProvider } from "$lib/settings/schema";
  import type { DraftToggleKey } from "$lib/settings/schema";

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
  export let autoPastePermission: AutoPastePermission = "native";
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
  export let onRequestAutoPastePermission: () => void;
  export let onSubmitRecordingShortcut: () => void;
  export let onReapplyRecordingShortcut: () => void;
  export let onClearRecordingShortcut: () => void;

  const preferences = [
    { control: settingsControls.autoCopy, key: "autoCopy" },
    { control: settingsControls.saveHistory, key: "saveTranscriptionHistory" },
    { control: settingsControls.saveAudio, key: "saveAudioFiles" }
  ] as const;

  $: selectedModelId = selectedTranscriptionModel(settingsDraft) ?? selectedProvider?.defaultModel;
  $: selectedModel = selectedProvider?.models.find((model) => model.id === selectedModelId);
  $: modelDownloadPercent = whisperModelDownload
    ? Math.floor(100 * whisperModelDownload.downloadedBytes / whisperModelDownload.totalBytes)
    : 0;

  $: recordingShortcutTokens = getRecordingShortcutDisplayTokens(recordingShortcutDraft);
  $: recordingShortcutHelperMessage =
    recordingShortcutCaptureFeedback !== ""
      ? recordingShortcutCaptureFeedback
      : isCapturingRecordingShortcut
        ? "Press the full combination now. The same shortcut starts and stops recording."
        : recordingShortcutTokens.length > 0
          ? "Review the captured shortcut, then save it to start and stop recording from anywhere."
          : "Focus this field and press the keys you want to use. Include at least one modifier or choose a function key.";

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
  <div class="settings-rows">
    <div class="setting-row">
      <div>
        <label class="setting-title" for={settingsControls.provider.controlId}>{settingsControls.provider.label}</label>
        <p class="setting-description">Use local Whisper, a cloud provider, or local recording only.</p>
      </div>
      <div class="setting-control">
        <select
          id={settingsControls.provider.controlId}
          class="setting-select"
          value={settingsDraft.provider ?? ""}
          disabled={disableProviderSelection || transcriptionProviders.length === 0}
          on:change={(event) => onUpdateProvider(
            transcriptionProviders.find((provider) => provider.id === event.currentTarget.value)?.id ?? null
          )}
        >
          <option value="">Local recording only</option>
          {#each transcriptionProviders as provider (provider.id)}
            <option value={provider.id}>{provider.label}</option>
          {/each}
        </select>
        {#if providerCatalogError}
          <p class="status-copy">{providerCatalogError}</p>
        {/if}
      </div>
    </div>

    {#if selectedProvider}
      {#if selectedProvider.models.length > 0}
        <div class="setting-row">
          <div>
            <label class="setting-title" for={settingsControls.model.controlId}>{settingsControls.model.label}</label>
            <p class="setting-description">Choose a model for {selectedProvider.label}.</p>
          </div>
          <div class="setting-control">
            <select
              id={settingsControls.model.controlId}
              class="setting-select"
              value={selectedModelId}
              disabled={whisperModelDownload !== null}
              on:change={(event) => (selectedProvider?.setup === "localModel"
                ? onUpdateWhisperModel
                : onUpdateOpenRouterModel)(event.currentTarget.value)}
            >
              {#each selectedProvider.models as model (model.id)}
                <option value={model.id}>{model.label}</option>
              {/each}
            </select>
          </div>
        </div>
      {:else}
        <div class="setting-row">
          <div class="setting-title">{settingsControls.model.label}</div>
          <p class="setting-description model-value">{selectedProvider.defaultModel}</p>
        </div>
      {/if}

      {#if selectedProvider.setup === "localModel"}
        <div class="setting-row">
          <div>
            <div class="setting-title">Offline model</div>
            <p class="setting-description">Audio stays on this device. Once installed, this model works offline.</p>
          </div>
          <div class="setting-control">
            {#if whisperModelDownload}
              <progress aria-label="Whisper model download" value={modelDownloadPercent} max="100"></progress>
              <p class="status-copy" role="status">
                {modelDownloadPercent === 100 ? "Verifying model…" : `Downloading model… ${modelDownloadPercent}%`}
              </p>
            {:else if whisperModelChecking}
              <p class="status-copy" role="status">Checking the installed model…</p>
            {:else if providerReady}
              <p class="status-copy status-ok" role="status">Model installed</p>
            {:else if selectedModel?.downloadSizeBytes}
              {@const model = selectedModel}
              {@const sizeBytes = selectedModel.downloadSizeBytes}
              <button
                id={settingsControls.installModel.controlId}
                class="primary-pill"
                type="button"
                disabled={isProviderSetupBusy}
                on:click={() => onInstallWhisperModel(model.id, sizeBytes)}
              >
                Install model ({Math.round(sizeBytes / 1_000_000)} MB)
              </button>
            {/if}
            {#if whisperModelStatusDetail}
              <p class="status-copy" role="status">{whisperModelStatusDetail}</p>
            {/if}
          </div>
        </div>
      {:else}
        <div class="setting-row">
          <div>
            <label class="setting-title" for={settingsControls.apiKey.controlId}>{selectedProvider.label} API key</label>
            <p class="setting-description">SpeakeX stores this key in your system keychain.</p>
          </div>
          <div class="setting-control">
            <ProviderApiKeyInput
              id={settingsControls.apiKey.controlId}
              providerLabel={selectedProvider.label}
              value={providerApiKeyDraft}
              saved={providerReady}
              onEdit={onEditProviderApiKey}
            />
            <div class="action-bar">
              <div class="action-group">
                <button
                  class="secondary-pill"
                  type="button"
                  on:click={onRemoveProviderApiKey}
                  disabled={!canRemoveProviderApiKey}
                >
                  Remove saved key
                </button>
              </div>
              <div class="action-group">
                <button
                  class="primary-pill"
                  type="button"
                  on:click={onSubmitProviderApiKey}
                  disabled={isProviderSetupBusy || providerApiKeyDraft.trim().length === 0}
                >
                  {providerApiKeyPrimaryActionLabel}
                </button>
              </div>
            </div>
            {#if providerApiKeyStatusMessage}
              <p class:status-ok={providerReady} class="status-copy">{providerApiKeyStatusMessage}</p>
            {/if}
          </div>
        </div>
      {/if}
    {/if}

    <div class="setting-row">
      <div>
        <label class="setting-title" for={settingsControls.language.controlId}>{settingsControls.language.label}</label>
        <p class="setting-description">Set the language of your recordings or let the provider detect it.</p>
      </div>
      <div class="setting-control">
        <select
          class="setting-select"
          id={settingsControls.language.controlId}
          value={selectedLanguage}
          on:change={(event) => onUpdateLanguage(event.currentTarget.value)}
        >
          {#each languageOptions as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </div>
    </div>
  </div>
{:else if section === "audio-input"}
  <div class="setting-row">
    <div class="setting-title">{settingsControls.microphone.label}</div>
    <div class="setting-control">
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
    </div>
  </div>
{:else if section === "appearance"}
  <div class="setting-row theme-row">
    <div>
      <label class="setting-title" for={settingsControls.theme.controlId}>{settingsControls.theme.label}</label>
    </div>
    <div class="setting-control">
      <select
        id={settingsControls.theme.controlId}
        class="setting-select theme-select"
        value={theme}
        on:change={(event) => onUpdateTheme(event.currentTarget.value === "light" ? "light" : "dark")}
      >
        <option value="light">Light</option>
        <option value="dark">Dark</option>
      </select>
    </div>
  </div>
{:else if section === "preferences"}
  <div class="settings-rows">
    {#each preferences as { control, key } (key)}
      <div class="setting-row preference-row">
        <div>
          <div class="setting-title">{control.label}</div>
          <p class="setting-description">{control.description}</p>
        </div>
        <button
          id={control.controlId}
          class:toggle-on={settingsDraft[key]}
          class="toggle"
          type="button"
          aria-pressed={settingsDraft[key]}
          aria-label={"Toggle " + control.label.toLowerCase()}
          on:click={() => onToggleSetting(key)}
        >
          <span class:thumb-on={settingsDraft[key]} class="toggle-thumb"></span>
        </button>
      </div>
    {/each}
    <div class="setting-row preference-row">
      <div>
        <div class="setting-title">{settingsControls.firstSteps.label}</div>
        <p class="setting-description">{settingsControls.firstSteps.description}</p>
      </div>
      <button id={settingsControls.firstSteps.controlId} class="secondary-pill" type="button"
        on:click={onOpenFirstSteps}>Open First steps</button>
    </div>
  </div>
{:else}
  <div class="settings-rows">
    <div class="setting-row">
      <div>
        <div class="setting-title">{settingsControls.recordingShortcut.label}</div>
        <p class="setting-description">Use the same shortcut to start and finish recording.</p>
      </div>
      <div class="setting-control">
        <button
          id={settingsControls.recordingShortcut.controlId}
          class:shortcut-capture-active={isCapturingRecordingShortcut}
          class="shortcut-capture"
          type="button"
          aria-label={settingsControls.recordingShortcut.label}
          aria-describedby="recording-shortcut-helper recording-shortcut-status"
          disabled={isRecordingShortcutBusy}
          on:focus={handleRecordingShortcutFocus}
          on:blur={handleRecordingShortcutBlur}
          on:keydown={handleRecordingShortcutKeydown}
        >
          <span class="shortcut-capture-label">
            {#if isCapturingRecordingShortcut}
              Listening for keys…
            {:else}
              Press keys to start/stop recording
            {/if}
          </span>
          {#if recordingShortcutTokens.length > 0}
            <span class="shortcut-token-list" aria-hidden="true">
              {#each recordingShortcutTokens as token}
                <kbd class="shortcut-token">{token}</kbd>
              {/each}
            </span>
          {:else}
            <span class="shortcut-placeholder">Click here, then press a shortcut</span>
          {/if}
        </button>
        <p
          id="recording-shortcut-helper"
          class:status-error={recordingShortcutCaptureFeedback !== ""}
          class="status-copy"
        >
          {usesDesktopShortcutSetup && !isCapturingRecordingShortcut
            ? "Your desktop assigns the system-wide shortcut. Keep SpeakeX running to use it from another app."
            : recordingShortcutHelperMessage}
        </p>
        <div class="action-bar">
          <div class="action-group">
            {#if !usesDesktopShortcutSetup}
              <button
                class="secondary-pill"
                type="button"
                on:click={onReapplyRecordingShortcut}
                disabled={!canReapplyRecordingShortcut || isTestingShortcut}
              >
                Apply saved shortcut
              </button>
            {/if}
            <button
              class="secondary-pill"
              type="button"
              on:click={onClearRecordingShortcut}
              disabled={!canClearRecordingShortcut || isTestingShortcut}
            >
              Remove shortcut
            </button>
          </div>
          <div class="action-group">
            <button
              class="primary-pill"
              type="button"
              on:click={onSubmitRecordingShortcut}
              disabled={!canSubmitRecordingShortcut || isTestingShortcut}
            >
              {recordingShortcutPrimaryActionLabel}
            </button>
          </div>
        </div>
        <p id="recording-shortcut-status" class="status-copy" aria-live="polite">{recordingShortcutStatusMessage}</p>
        <ShortcutTest
          triggerId={settingsControls.testShortcut.controlId}
          enabled={canTestRecordingShortcut}
          bind:waiting={isTestingShortcut}
        />
      </div>
    </div>
    <div class="setting-row preference-row">
      <div>
        <div class="setting-title">{settingsControls.autoPaste.label}</div>
        <div class="setting-description">
          When you stop a shortcut recording in another app, SpeakeX copies the transcript
          to the clipboard and tries to paste it into the active text field.
          {#if autoPastePermission !== "native" && !settingsDraft.pasteAfterShortcutRecording}
            Your desktop will ask for keyboard permission when you enable this.
          {/if}
        </div>
        {#if settingsDraft.pasteAfterShortcutRecording && autoPastePermission !== "native"}
          <p class="status-copy" aria-live="polite">
            {#if autoPastePermission === "requesting"}
              Waiting for your desktop to confirm keyboard access…
            {:else if autoPastePermission === "ready"}
              Keyboard access is enabled.
            {:else}
              Transcripts will be copied to the clipboard until you allow keyboard access.
            {/if}
          </p>
          {#if autoPastePermission === "needsPermission"}
            <button class="secondary-pill" type="button" disabled={isAutoPasteBusy}
              on:click={onRequestAutoPastePermission}>
              Allow keyboard access
            </button>
          {/if}
        {/if}
      </div>
      <button
        id={settingsControls.autoPaste.controlId}
        class:toggle-on={settingsDraft.pasteAfterShortcutRecording}
        class="toggle"
        type="button"
        aria-pressed={settingsDraft.pasteAfterShortcutRecording}
        aria-label="Toggle auto-paste outside SpeakeX"
        disabled={isAutoPasteBusy}
        on:click={() => onToggleSetting("pasteAfterShortcutRecording")}
      >
        <span
          class:thumb-on={settingsDraft.pasteAfterShortcutRecording}
          class="toggle-thumb"
        ></span>
      </button>
    </div>
  </div>
{/if}

<style>
  .setting-row {
    display: grid;
    align-items: start;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.7rem 1.75rem;
    padding: 1.05rem 0;
    border-bottom: 1px solid var(--line);
    overflow-wrap: anywhere;
  }

  @container settings-detail (min-width: 33rem) {
    .setting-row:not(.preference-row) {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.35fr);
    }

    .theme-row .setting-control {
      justify-self: end;
    }
  }

  .theme-row {
    align-items: center;
  }

  .setting-title {
    display: block;
    color: var(--ink);
    font-size: 0.94rem;
    font-weight: 600;
    line-height: 1.4;
  }

  .setting-description,
  .status-copy {
    margin: 0.25rem 0 0;
    color: var(--muted);
    font-size: 0.83rem;
    line-height: 1.5;
  }

  .status-copy:not(:first-child) {
    margin-top: 0.65rem;
  }

  .model-value {
    margin-top: 0;
  }

  .setting-control {
    min-width: 0;
  }

  .setting-control progress {
    display: block;
    width: 100%;
    accent-color: var(--ink);
  }

  .setting-select {
    width: 100%;
    min-width: 0;
    min-height: 2.35rem;
    box-sizing: border-box;
    border: 1px solid var(--field-border);
    border-radius: 0.55rem;
    background: var(--field);
    color: var(--ink);
  }

  .setting-select {
    padding: 0.5rem 0.65rem;
    font: inherit;
    font-size: 0.87rem;
  }

  .theme-select {
    width: 8rem;
    max-width: 100%;
  }

  .setting-select:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .primary-pill,
  .secondary-pill {
    border-radius: 0.5rem;
    padding: 0.5rem 0.7rem;
    font-size: 0.83rem;
    font-weight: 600;
  }

  .primary-pill {
    background: var(--ink);
    color: var(--canvas);
  }

  .primary-pill:hover:not(:disabled) {
    background: var(--muted);
  }

  .primary-pill:disabled {
    opacity: 0.45;
  }

  .status-copy.status-ok {
    color: var(--success);
  }

  .status-copy.status-error {
    color: var(--danger);
  }

  .action-bar,
  .action-group {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
    min-width: 0;
  }

  .action-bar {
    justify-content: space-between;
    margin-top: 0.7rem;
  }

  .preference-row {
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
  }

  .shortcut-capture {
    box-sizing: border-box;
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.65rem;
    padding: 1rem 1.1rem;
    border-radius: 0.65rem;
    border: 1px solid var(--field-border);
    background: var(--surface);
    text-align: left;
    transition: border-color 0.2s, background 0.2s, box-shadow 0.2s;
  }

  .shortcut-capture:hover {
    background: var(--hover);
  }

  .shortcut-capture:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .shortcut-capture:focus-visible,
  .shortcut-capture.shortcut-capture-active {
    outline: none;
    border-color: var(--focus);
    background: var(--selected);
    box-shadow: 0 0 0 3px var(--selected);
  }

  .shortcut-capture-label {
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .shortcut-placeholder {
    color: var(--ink);
    font-size: 1rem;
    line-height: 1.5;
  }

  .shortcut-token-list {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .shortcut-token {
    min-width: 2.25rem;
    padding: 0.45rem 0.7rem;
    border-radius: 10px;
    border: 1px solid var(--field-border);
    background: var(--selected);
    color: var(--ink);
    font: inherit;
    font-weight: 600;
    text-align: center;
    box-shadow: inset 0 -1px 0 rgba(0, 0, 0, 0.18);
  }

  .secondary-pill {
    background: var(--surface);
    color: var(--ink);
    border: 1px solid var(--field-border);
    border-radius: 8px;
    transition: background 0.2s, border-color 0.2s;
  }

  .secondary-pill:hover:not(:disabled) {
    background: var(--hover);
  }

  .secondary-pill:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .toggle {
    width: 44px;
    height: 24px;
    background: var(--toggle-off);
    border-radius: 12px;
    position: relative;
    transition: background 0.2s;
    flex-shrink: 0;
  }

  .toggle.toggle-on {
    background: var(--ink);
  }

  .toggle-thumb {
    width: 20px;
    height: 20px;
    background: #ffffff;
    border-radius: 50%;
    position: absolute;
    top: 2px;
    left: 2px;
    transition: left 0.2s;
  }

  .toggle-thumb.thumb-on {
    background: var(--canvas);
    left: 22px;
  }
</style>
