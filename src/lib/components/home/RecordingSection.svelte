<script lang="ts">
  import { tick } from "svelte";
  import { formatFileName } from "$lib/features/home/presenters";
  import type { FirstStepsOptions } from "$lib/features/recording/first-steps";
  import type { ProviderKeyView, RecorderSetup } from "$lib/features/settings/workspace";
  import { getRecordingShortcutDisplayTokens } from "$lib/features/shortcut/presenter";
  import type { ActiveRecordingSession, RecordingStatus } from "$lib/native/recording";
  import { copyTranscript, type Transcript } from "$lib/native/transcription";
  import type { RecordedAudioMetadata } from "$lib/types/app-shell";
  import LiveWaveform from "../ui/LiveWaveform.svelte";
  import FirstSteps from "./FirstSteps.svelte";
  import ProviderKeyDialog from "./ProviderKeyDialog.svelte";

  export let recordingSession: ActiveRecordingSession | null;
  export let recordingStatus: RecordingStatus | null;
  export let recordingCommand: "starting" | "stopping" | "cancelling" | null;
  export let isRunningTranscription: boolean;
  export let isRetryingLocal: boolean;
  export let transcript: Transcript | null;
  export let editedText: string;
  export let onEditTranscript: (value: string) => void;
  export let transcriptLanguage: string | null;
  export let transcriptProviderLabel: string;
  export let recordedAudio: RecordedAudioMetadata | null;
  export let hasTranscribableRecordedAudio: boolean;
  export let outcomeWarnings: string[];
  export let workflowError: string;
  export let canStartRecording: boolean;
  export let canDiscardRecording: boolean;
  export let canConfirmRecordingAndTranscribe: boolean;
  export let canRunManualTranscription: boolean;
  export let canRetryLocalSteps: boolean;
  export let manualTranscriptionActionLabel: string;
  export let transcriptionProviderOnStop: string | null;
  export let microphoneLabel: string;
  export let microphoneMessage: string;
  export let providerLabel: string | null;
  export let providerError: string;
  export let setup: RecorderSetup;
  export let providerKey: ProviderKeyView;
  export let firstSteps: FirstStepsOptions | null = null;
  export let recordingShortcut: string | null;
  export let onBeginRecording: () => Promise<void>;
  export let onDiscardRecording: () => void;
  export let onConfirmRecordingAndTranscribe: () => void;
  export let onStartManualTranscription: () => void;
  export let onInstallWhisperModel: (modelId: string, sizeBytes: number) => Promise<void>;
  export let onEditProviderApiKey: (value: string) => void;
  export let onSubmitProviderApiKey: () => Promise<void>;
  export let onOpenSettings: () => void;
  export let onChooseCloudProvider: () => void;

  let lastCopiedText: string | null = null;
  let isCopying = false;
  let copyError = "";
  let confirmRecordAgain = false;
  let configuringProvider: string | null = null;
  let captureButton: HTMLButtonElement | undefined;
  let setupButton: HTMLButtonElement | undefined;
  let testButton: HTMLButtonElement | undefined;
  let pageHeading: HTMLHeadingElement;

  $: shortcutTokens = getRecordingShortcutDisplayTokens(recordingShortcut);
  $: activeStatus = recordingSession && recordingStatus?.activeSessionId === recordingSession.id
    ? recordingStatus
    : null;
  $: elapsedMs = activeStatus?.elapsedMs ?? 0;
  $: transcriptDuration = transcript?.durationMs ?? recordedAudio?.durationMs ?? null;
  $: idleHeading = setup.kind === "installing"
    ? "Installing " + setup.modelLabel
    : setup.kind === "checking"
      ? "Preparing transcription"
      : setup.kind !== "ready"
        ? "Set up transcription"
        : microphoneLabel ? "Ready to record" : "Waiting for microphone";
  $: showTranscript = transcript !== null && recordingSession === null && !isRunningTranscription;
  $: showFirstSteps = firstSteps !== null && recordingSession === null && recordingCommand === null &&
    !isRunningTranscription && (!hasTranscribableRecordedAudio || showTranscript);
  $: if (recordingSession) {
    confirmRecordAgain = false;
    lastCopiedText = null;
    copyError = "";
  }
  $: if (configuringProvider && (setup.kind === "ready" || recordingSession)) void closeProviderSetup();
  $: actionLabel = recordingCommand === "starting"
    ? "Starting recording…"
    : recordingCommand === "stopping"
      ? "Stopping recording…"
      : recordingCommand === "cancelling"
        ? "Discarding recording…"
        : recordingSession
          ? transcriptionProviderOnStop ? "Stop and transcribe" : "Stop recording"
          : hasTranscribableRecordedAudio ? manualTranscriptionActionLabel : "Start recording";
  $: actionAccessibleLabel = recordingSession && recordingCommand === null && transcriptionProviderOnStop
    ? actionLabel + " with " + transcriptionProviderOnStop
    : actionLabel;
  $: actionEnabled = recordingCommand === null && !isRunningTranscription &&
    (recordingSession
      ? canConfirmRecordingAndTranscribe
      : hasTranscribableRecordedAudio ? canRunManualTranscription : canStartRecording);
  $: showCaptureAction = !isRunningTranscription && (
    recordingSession !== null || (hasTranscribableRecordedAudio
      ? canRunManualTranscription
      : setup.kind === "ready")
  );

  async function restoreCaptureFocus() {
    await tick();
    (captureButton ?? testButton ?? setupButton ?? pageHeading)?.focus();
  }

  async function recordTest() {
    if (showTranscript) {
      recordAgain();
      return;
    }
    await onBeginRecording();
    await restoreCaptureFocus();
  }

  async function dismissFirstSteps() {
    firstSteps?.onDismiss();
    await restoreCaptureFocus();
  }

  async function installModel(modelId: string, sizeBytes: number) {
    await onInstallWhisperModel(modelId, sizeBytes);
    await restoreCaptureFocus();
  }

  async function closeProviderSetup() {
    configuringProvider = null;
    onEditProviderApiKey("");
    await restoreCaptureFocus();
  }

  function formatTimer(durationMs: number): string {
    const seconds = Math.floor(durationMs / 1000);
    return [Math.floor(seconds / 60), seconds % 60].map((part) => String(part).padStart(2, "0")).join(":");
  }

  function formatFileSize(sizeBytes: number): string {
    if (sizeBytes < 1024) return sizeBytes + " B";
    if (sizeBytes < 1024 * 1024) return (sizeBytes / 1024).toFixed(1) + " KB";
    return (sizeBytes / (1024 * 1024)).toFixed(1) + " MB";
  }

  function activateRecorder() {
    if (recordingSession) {
      onConfirmRecordingAndTranscribe();
    } else if (hasTranscribableRecordedAudio) {
      onStartManualTranscription();
    } else {
      onBeginRecording();
    }
  }

  async function copyEditedText() {
    const text = editedText;
    isCopying = true;
    copyError = "";

    try {
      await copyTranscript(text);
      if (editedText === text && recordingSession === null) {
        lastCopiedText = text;
      }
    } catch {
      copyError = "Couldn’t copy the transcript. Try again or select the text to copy it.";
    } finally {
      isCopying = false;
    }
  }

  function recordAgain() {
    if ((canRetryLocalSteps || (editedText !== transcript?.text && editedText !== lastCopiedText)) &&
        !confirmRecordAgain) {
      confirmRecordAgain = true;
      return;
    }
    confirmRecordAgain = false;
    onBeginRecording();
  }
</script>

{#snippet microphoneIcon()}
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.65" stroke-linecap="round" aria-hidden="true">
    <rect x="9" y="2" width="6" height="12" rx="3" />
    <path d="M5 10v1a7 7 0 0 0 14 0v-1M12 18v4M9 22h6" />
  </svg>
{/snippet}

{#snippet setupControls(inFirstSteps = false)}
  <div class="setup-controls" class:step-controls={inFirstSteps}>
    {#if setup.kind === "checking" && inFirstSteps}
      <p class="notice" role="status">Checking transcription setup…</p>
    {:else if setup.kind === "installing"}
      <p class="notice">{inFirstSteps ? "Installing " + setup.modelLabel + "…" : "Recording becomes available after installation."}</p>
      <div class="install-progress">
        <progress aria-label="Whisper model download" value={setup.percent} max="100"></progress>
        <span role="status">{setup.percent === 100 ? "Verifying model…" : setup.percent + "%"}</span>
      </div>
    {:else if setup.kind === "install"}
      {@const model = setup}
      {#if !inFirstSteps}<p class="notice">Install {model.modelLabel} to start recording.</p>{/if}
      <div class="capture-actions">
        <button class="primary" type="button" bind:this={setupButton}
          on:click={() => installModel(model.modelId, model.sizeBytes)}>
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M12 3v12m-4-4 4 4 4-4M5 16v4h14v-4" />
          </svg>
          Install {model.modelLabel}
        </button>
        <button class="quiet" type="button" on:click={inFirstSteps ? onChooseCloudProvider : onOpenSettings}>
          {inFirstSteps ? "Use a cloud provider" : "Change provider"}
        </button>
      </div>
      <p class="setup-detail">{Math.round(model.sizeBytes / 1_000_000)} MB · Runs on your device</p>
      {#if model.error}<p class="error-note" role="alert">{model.error}</p>{/if}
    {:else if setup.kind === "configure"}
      {@const provider = setup.providerLabel}
      <p class="notice">Save {provider === "OpenAI" ? "an" : "a"} {provider} API key to start recording.</p>
      <div class="capture-actions">
        <button class="primary" type="button" bind:this={setupButton}
          on:click={() => (configuringProvider = provider)}>Configure {provider}</button>
        <button class="quiet" type="button" on:click={onOpenSettings}>Change provider</button>
      </div>
    {:else if setup.kind === "choose"}
      <p class="notice">Choose a transcription provider to start recording.</p>
      <div class="capture-actions">
        <button class="primary" type="button" bind:this={setupButton} on:click={onOpenSettings}>Choose provider</button>
      </div>
    {/if}
  </div>
{/snippet}

<div class="recorder-view">
  {#if recordingSession}
    {#key recordingSession.id}
      <LiveWaveform snapshot={activeStatus} />
    {/key}
  {/if}

  <header class="page-header">
    <h1 tabindex="-1" bind:this={pageHeading}>Recorder</h1>
    {#if providerLabel}
      <button class="provider-button" type="button" aria-label={"Transcription settings for " + providerLabel}
        on:click={onOpenSettings}>
        {providerLabel}
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="m4 6 4 4 4-4" />
        </svg>
      </button>
    {/if}
  </header>

  {#if showTranscript && transcript}
    <section class="document" aria-labelledby="transcript-heading">
      <header class="document-header">
        <h2 id="transcript-heading">Transcript</h2>
        <div class="document-actions">
          {#if setup.kind === "ready"}
            <button class="secondary" type="button" bind:this={captureButton}
              disabled={!canStartRecording || isCopying} on:click={recordAgain}>
              {recordingCommand === "starting" ? "Starting recording…" : "Record again"}
            </button>
          {/if}
          <button class="primary" type="button" disabled={isCopying || editedText.trim() === ""} on:click={copyEditedText}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor"
              stroke-width="1.8" stroke-linejoin="round" aria-hidden="true">
              <rect x="8" y="8" width="12" height="12" rx="2" />
              <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
            </svg>
            Copy text
          </button>
        </div>
      </header>

      {#if confirmRecordAgain && setup.kind === "ready"}
        <section class="confirmation" aria-label="Start a new recording">
          <p>{canRetryLocalSteps
            ? "This transcript has unfinished local save steps."
            : "A new recording will close this transcript and its current edits."}</p>
          <div>
            <button class="secondary" type="button" on:click={() => (confirmRecordAgain = false)}>Keep editing</button>
            <button class="secondary" type="button" disabled={!canStartRecording || isCopying} on:click={recordAgain}>
              Start new recording
            </button>
          </div>
        </section>
      {/if}

      <textarea
        aria-labelledby="transcript-heading"
        value={editedText}
        spellcheck="false"
        placeholder="Edit transcript"
        on:input={(event) => {
          onEditTranscript(event.currentTarget.value);
          copyError = "";
        }}
      ></textarea>

      <footer class="document-footer">
        <div class="metadata">
          {#if transcriptProviderLabel}<span>{transcriptProviderLabel}</span>{/if}
          {#if transcriptLanguage}<span>{transcriptLanguage}</span>{/if}
          {#if transcriptDuration !== null}<span>{formatTimer(transcriptDuration)}</span>{/if}
        </div>
        <div class="copy-feedback" aria-live="polite">
          {#if lastCopiedText === editedText}Copied to clipboard{/if}
        </div>
        {#if showFirstSteps}
          <button class="quiet" type="button" on:click={() => document.getElementById("first-steps-heading")?.focus()}>
            Continue first steps
          </button>
        {/if}
      </footer>
      {#if copyError}<p class="error-note" role="alert">{copyError}</p>{/if}
    </section>
  {:else if !showFirstSteps}
    <div class="capture-space">
      <section class="capture" class:active={recordingSession !== null} aria-labelledby="capture-heading">
        {#if recordingSession}
          <div class="recording-status">
            <span class="recording-dot" aria-hidden="true"></span>
            <h2 id="capture-heading">Recording</h2>
            <span aria-hidden="true">·</span>
            <time class="timer" aria-label="Elapsed time">{formatTimer(elapsedMs)}</time>
          </div>
        {:else if isRunningTranscription}
          <div class="capture-mark" aria-hidden="true">{@render microphoneIcon()}</div>
          <h2 id="capture-heading" role="status">{isRetryingLocal ? "Finishing local save" : "Transcribing"}</h2>
        {:else if hasTranscribableRecordedAudio}
          <h2 id="capture-heading">Recorded audio</h2>
        {:else}
          <div class="capture-mark" aria-hidden="true">{@render microphoneIcon()}</div>
          <h2 id="capture-heading" aria-live="polite">{idleHeading}</h2>
        {/if}

        {#if !recordingSession && !isRunningTranscription && !hasTranscribableRecordedAudio && setup.kind === "ready"}
          {#if microphoneLabel || setup.modelLabel}
            <div class="metadata">
              {#if microphoneLabel}<span>{microphoneLabel}</span>{/if}
              {#if setup.modelLabel}<span>{setup.modelLabel}</span>{/if}
            </div>
          {/if}
        {/if}

        {#if showCaptureAction || ((recordingSession || hasTranscribableRecordedAudio) && !isRunningTranscription)}
          <div class="capture-actions">
            {#if showCaptureAction}
              <button class="primary capture-action" type="button" aria-label={actionAccessibleLabel}
                bind:this={captureButton} on:click={activateRecorder} disabled={!actionEnabled}>
                {#if recordingSession}
                  <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
                    <rect x="3" y="3" width="10" height="10" rx="2" />
                  </svg>
                {:else if !hasTranscribableRecordedAudio}
                  {@render microphoneIcon()}
                {/if}
                <span>{actionLabel}</span>
              </button>
            {/if}
            {#if (recordingSession || hasTranscribableRecordedAudio) && !isRunningTranscription}
              <button class="quiet danger" type="button" disabled={!canDiscardRecording} on:click={onDiscardRecording}>
                Discard recording
              </button>
            {/if}
          </div>
        {/if}

        {#if !recordingSession && !isRunningTranscription && setup.kind !== "ready"}
          {@render setupControls()}
        {/if}

        {#if recordingSession}
          <footer class="capture-footer metadata">
            <span>{recordingSession.inputDeviceName}</span>
            {#if activeStatus?.maxDurationMs}<span>{formatTimer(activeStatus.maxDurationMs)} max</span>{/if}
          </footer>
        {:else if hasTranscribableRecordedAudio && recordedAudio && !isRunningTranscription}
          <footer class="metadata">
            <span>{recordedAudio.inputDeviceName}</span>
            {#if recordedAudio.durationMs !== null}<span>{formatTimer(recordedAudio.durationMs)}</span>{/if}
          </footer>
        {:else if setup.kind === "ready" && canStartRecording && shortcutTokens.length > 0}
          <span class="shortcut" aria-label={"Recording shortcut " + shortcutTokens.join(" ")}>
            {#each shortcutTokens as token}<kbd>{token}</kbd>{/each}
          </span>
        {/if}
      </section>
    </div>
  {/if}

  {#if showFirstSteps && firstSteps}
    {#snippet transcriptionControls()}
      {@render setupControls(true)}
    {/snippet}
    <FirstSteps
      options={{ ...firstSteps, onDismiss: dismissFirstSteps }}
      transcriptionReady={setup.kind === "ready"}
      {providerLabel}
      modelLabel={setup.kind === "ready" ? setup.modelLabel : null}
      {transcriptionControls}
      {microphoneLabel}
      {microphoneMessage}
      canRecordTest={canStartRecording}
      onRecordTest={recordTest}
      bind:testButton
    />
  {:else if showTranscript && setup.kind !== "ready" && setup.kind !== "checking"}
    {@render setupControls()}
  {/if}

  <div class="details">
    {#if workflowError}<p class="error-note" role="alert">{workflowError}</p>{/if}
    {#if hasTranscribableRecordedAudio && recordedAudio?.limitReached && !isRunningTranscription}
      <p class="notice" role="status">Recording stopped at the time limit. The audio is ready to transcribe.</p>
    {/if}
    {#if !showFirstSteps && !recordingSession && !isRunningTranscription && microphoneMessage}
      <p class="notice" role="status">{microphoneMessage}</p>
    {/if}
    {#if !isRunningTranscription && providerError}
      <p class="error-note" role="alert">{providerError}</p>
    {/if}
    {#if showTranscript && hasTranscribableRecordedAudio && canRunManualTranscription}
      <button class="secondary" type="button" on:click={onStartManualTranscription}>
        {manualTranscriptionActionLabel}
      </button>
    {/if}
    {#if outcomeWarnings.length > 0}
      <ul class="warnings" aria-label="Transcription warnings" role="status">
        {#each outcomeWarnings as warning}<li>{warning}</li>{/each}
      </ul>
    {/if}
    {#if hasTranscribableRecordedAudio && recordedAudio && !isRunningTranscription}
      <details>
        <summary>Audio details</summary>
        <dl>
          <div><dt>File</dt><dd title={recordedAudio.path}>{formatFileName(recordedAudio.path)}</dd></div>
          <div><dt>Size</dt><dd>{formatFileSize(recordedAudio.fileSizeBytes)}</dd></div>
          <div><dt>Format</dt><dd>{recordedAudio.mimeType}</dd></div>
          <div><dt>Sample rate</dt><dd>{recordedAudio.sampleRateHz} Hz</dd></div>
          <div><dt>Channels</dt><dd>{recordedAudio.channels}</dd></div>
          {#if recordedAudio.limitReached}<div><dt>Limit reached</dt><dd>Yes</dd></div>{/if}
        </dl>
      </details>
    {/if}
  </div>

  {#if configuringProvider}
    <ProviderKeyDialog
      providerLabel={configuringProvider}
      state={providerKey}
      onEdit={onEditProviderApiKey}
      onSave={onSubmitProviderApiKey}
      onClose={closeProviderSetup}
    />
  {/if}
</div>

<style>
  .recorder-view {
    position: relative;
    isolation: isolate;
    box-sizing: border-box;
    width: 100%;
    min-height: 100%;
    padding: clamp(1rem, 3vw, 2rem);
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  h1, h2, p { margin: 0; }
  h1 { font-size: 1.15rem; font-weight: 640; letter-spacing: -0.025em; }
  h2 { font-size: 1rem; font-weight: 620; letter-spacing: -0.012em; }

  .page-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
  }

  .page-header h1 { background: var(--canvas); }

  .provider-button {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-height: 2.2rem;
    padding: 0.3rem 0.6rem;
    border-radius: 0.45rem;
    background: var(--canvas);
    color: var(--muted);
    font-size: 0.83rem;
  }

  .provider-button:hover { color: var(--ink); background: var(--navigation-hover); }

  .capture-space {
    display: grid;
    flex: 1;
    align-items: center;
    justify-items: center;
    min-height: 14rem;
  }

  .capture {
    width: min(100%, 38rem);
    min-width: 0;
    box-sizing: border-box;
    display: grid;
    justify-items: center;
    gap: 0.7rem;
    padding-block: 1.35rem;
    text-align: center;
  }

  .capture h2 { font-size: clamp(1.5rem, 3.4vw, 2.05rem); font-weight: 570; letter-spacing: -0.045em; }

  .capture-mark {
    display: grid;
    place-items: center;
    width: 2.65rem;
    height: 2.65rem;
    margin-bottom: 0.25rem;
    border-radius: 0.85rem;
    background: var(--surface);
  }

  .recording-status {
    display: flex;
    align-items: center;
    gap: 0.48rem;
    padding: 0.3rem 0.75rem;
    border-radius: 999px;
    background: var(--canvas);
    color: var(--muted);
    font-size: 0.82rem;
  }

  .recording-status h2 { font: inherit; font-weight: 600; letter-spacing: normal; color: var(--ink); }
  .recording-dot { width: 0.45rem; height: 0.45rem; border-radius: 50%; background: var(--danger); }
  .timer { font-variant-numeric: tabular-nums; }

  .setup-controls {
    width: min(100%, 38rem);
    align-self: center;
    display: grid;
    justify-items: center;
    gap: 0.6rem;
    text-align: center;
  }

  .setup-controls:empty { display: none; }
  .step-controls { width: 100%; justify-items: start; gap: 0.25rem; text-align: start; }
  .step-controls .capture-actions { justify-content: flex-start; margin-block: 0.1rem; }
  .setup-detail { color: var(--muted); font-size: 0.77rem; }

  .capture-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 0.45rem 0.65rem;
    margin-block: 0.35rem;
  }

  .capture.active .quiet, .capture-footer { background: var(--canvas); }

  .metadata {
    display: flex;
    justify-content: center;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem 0.6rem;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .metadata span { overflow-wrap: anywhere; max-width: 100%; }

  .metadata span:not(:first-child)::before {
    content: "·";
    margin-right: 0.6rem;
  }

  .capture-footer { padding: 0.2rem 0.65rem; border-radius: 999px; }

  .install-progress { display: flex; align-items: center; flex-wrap: wrap; gap: 0.7rem; font-size: 0.8rem; color: var(--muted); }
  .install-progress progress { width: min(12rem, 43vw); height: 0.55rem; accent-color: var(--ink); }

  .shortcut { display: flex; justify-content: center; flex-wrap: wrap; gap: 0.25rem; }
  kbd {
    min-width: 0.8rem;
    padding: 0.16rem 0.32rem;
    border: 1px solid var(--field-border);
    border-radius: 0.28rem;
    background: var(--field);
    color: var(--ink);
    font: 500 0.71rem/1.15 ui-monospace, monospace;
  }

  .primary, .secondary, .quiet {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 0.5rem;
    min-height: 2.45rem;
    padding: 0.45rem 0.9rem;
    border-radius: 999px;
    font-weight: 640;
    font-size: 0.85rem;
  }

  .primary { background: var(--ink); color: var(--canvas); }
  .primary:hover:not(:disabled) { opacity: 0.86; }
  .secondary { border: 1px solid var(--field-border); background: var(--field); }
  .secondary:hover:not(:disabled) { background: var(--hover); }
  .quiet { min-height: 2rem; color: var(--muted); font-weight: 530; }
  .quiet:hover:not(:disabled) { background: var(--navigation-hover); color: var(--ink); }
  .danger:hover:not(:disabled) { color: var(--danger); }
  :is(.primary, .secondary, .quiet):disabled { opacity: 0.48; }

  .document {
    display: flex;
    flex-direction: column;
    width: min(100%, 46rem);
    align-self: center;
    flex: 1;
  }
  .document-header, .document-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem;
    flex-wrap: wrap;
    padding-block: 0.6rem;
  }

  .document-footer { min-height: 2.4rem; }
  .document-footer .metadata { justify-content: flex-start; }
  .document-actions, .confirmation div { display: flex; flex-wrap: wrap; gap: 0.5rem; }

  textarea {
    box-sizing: border-box;
    width: 100%;
    flex: 1 1 18rem;
    min-height: 12rem;
    border: 1px solid var(--line);
    border-radius: 0.75rem;
    resize: vertical;
    padding: 1.35rem clamp(0.8rem, 3vw, 1.5rem);
    background: var(--surface);
    color: var(--ink);
    font-family: inherit;
    font-size: 1rem;
    line-height: 1.8;
    outline-offset: -2px;
  }

  .copy-feedback { color: var(--success); font-size: 0.82rem; }
  .document .error-note { margin-bottom: 0.6rem; }
  .confirmation {
    padding: 0.8rem 1rem;
    background: var(--surface);
    border-radius: 0.65rem;
    margin-bottom: 0.6rem;
    color: var(--ink);
    display: grid;
    gap: 0.55rem;
    font-size: 0.85rem;
  }

  .details { display: grid; justify-items: start; gap: 0.6rem; width: min(100%, 46rem); margin-inline: auto; }
  .details:empty { display: none; }
  .notice, .error-note, .warnings, details { font-size: 0.85rem; line-height: 1.5; }
  .notice, details { color: var(--muted); }
  .error-note, .warnings { color: var(--danger); }
  .warnings { padding-inline-start: 1.2rem; margin: 0; }
  dl { display: flex; flex-wrap: wrap; gap: 0.75rem 1rem; margin: 0.45rem 0 0; }
  dt { font-size: 0.75rem; }
  dd { margin: 0; overflow-wrap: anywhere; color: var(--ink); }

  @media (max-width: 450px) {
    .document-header { align-items: flex-start; flex-direction: column; }
  }
</style>
