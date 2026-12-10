<script lang="ts">
  import { tick } from "svelte";
  import { formatFileName } from "$lib/features/home/presenters";
  import type { RecorderSetup } from "$lib/features/settings/workspace";
  import { getRecordingShortcutDisplayTokens } from "$lib/features/shortcut/presenter";
  import type { ActiveRecordingSession, RecordingStatus } from "$lib/native/recording";
  import { copyTranscript, type Transcript } from "$lib/native/transcription";
  import type { RecordedAudioMetadata } from "$lib/types/app-shell";
  import ControlButton from "../ui/ControlButton.svelte";
  import ShortcutKeys from "../ui/ShortcutKeys.svelte";

  export let recordingSession: ActiveRecordingSession | null;
  export let recordingStatus: RecordingStatus | null;
  export let liveTranscript: string;
  export let liveDraft: { stable: string; tail: string } | null;
  export let livePreviewPaused: boolean;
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
  export let recordingShortcut: string | null;
  export let onBeginRecording: (livePreview: boolean) => Promise<void>;
  export let onDiscardRecording: () => void;
  export let onConfirmRecordingAndTranscribe: () => void;
  export let onStartManualTranscription: () => void;
  export let onInstallWhisperModel: (modelId: string, sizeBytes: number) => Promise<void>;
  export let onOpenSettings: () => void;

  let lastCopiedText: string | null = null;
  let isCopying = false;
  let copyError = "";
  let confirmRecordAgain = false;
  let transcriptField: HTMLTextAreaElement;
  let captureButton: HTMLButtonElement | undefined;
  let setupButton: HTMLButtonElement | undefined;
  let pageHeading: HTMLHeadingElement;

  $: shortcutTokens = getRecordingShortcutDisplayTokens(recordingShortcut);
  $: activeStatus = recordingSession && recordingStatus?.activeSessionId === recordingSession.id
    ? recordingStatus
    : null;
  $: elapsedMs = activeStatus?.elapsedMs ?? 0;
  $: transcriptDuration = transcript?.durationMs ?? recordedAudio?.durationMs ?? null;
  $: showTranscript = transcript !== null && recordingSession === null && !isRunningTranscription;
  $: draftText = liveDraft ? liveDraft.stable + liveDraft.tail : "";
  $: liveText = [liveTranscript, draftText].filter(Boolean).join(" ");
  $: fieldText = transcript !== null && !recordingSession ? editedText : liveText;
  $: showPreviewPaused = recordingSession !== null && recordingCommand === null && livePreviewPaused;
  $: fieldPlaceholder = isRunningTranscription
    ? "Preparing the final transcript…"
    : showPreviewPaused
      ? "Live transcription is paused."
      : recordingSession
        ? "Listening for speech…"
        : hasTranscribableRecordedAudio
          ? "Transcribe the recorded audio to fill this field."
          : setup.kind === "ready"
            ? "Your words will appear here as you speak."
            : "Set up Local Whisper to start transcribing.";
  $: if (transcriptField && !showTranscript) void followLiveText(transcriptField, fieldText);
  $: if (recordingSession) {
    confirmRecordAgain = false;
    lastCopiedText = null;
    copyError = "";
  }
  $: actionLabel = isRunningTranscription
    ? isRetryingLocal ? "Saving transcript…" : "Finalizing transcript…"
    : recordingCommand === "starting"
    ? "Starting recording…"
    : recordingCommand === "stopping"
      ? "Stopping recording…"
      : recordingCommand === "cancelling"
        ? "Discarding recording…"
        : recordingSession
          ? transcriptionProviderOnStop ? "Stop and transcribe" : "Stop recording"
          : showTranscript ? "Record again"
            : hasTranscribableRecordedAudio ? manualTranscriptionActionLabel : "Start recording";
  $: actionAccessibleLabel = recordingSession && recordingCommand === null && transcriptionProviderOnStop
    ? actionLabel + " with " + transcriptionProviderOnStop
    : actionLabel;
  $: actionEnabled = recordingCommand === null && !isRunningTranscription &&
    (recordingSession
      ? canConfirmRecordingAndTranscribe
      : hasTranscribableRecordedAudio && !showTranscript ? canRunManualTranscription : canStartRecording);
  $: showCaptureAction = isRunningTranscription || recordingSession !== null ||
    (setup.kind === "ready" && (showTranscript || !hasTranscribableRecordedAudio || canRunManualTranscription));

  async function restoreCaptureFocus() {
    await tick();
    (captureButton ?? setupButton ?? pageHeading)?.focus();
  }

  async function installModel(modelId: string, sizeBytes: number) {
    await onInstallWhisperModel(modelId, sizeBytes);
    await restoreCaptureFocus();
  }

  async function followLiveText(field: HTMLTextAreaElement, text: string) {
    if (field.value === text) return;
    const { scrollTop, selectionStart, selectionEnd } = field;
    const selecting = document.activeElement === field && selectionStart !== selectionEnd;
    const atEnd = field.scrollHeight - scrollTop - field.clientHeight < 28;
    await tick();
    if (!field.isConnected || !field.readOnly || field.value !== text) return;
    if (selecting && document.activeElement === field) {
      field.setSelectionRange(selectionStart, selectionEnd);
    }
    field.scrollTop = atEnd && !selecting ? field.scrollHeight : scrollTop;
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
    if (!actionEnabled) return;
    if (recordingSession) {
      onConfirmRecordingAndTranscribe();
    } else if (showTranscript) {
      recordAgain();
    } else if (hasTranscribableRecordedAudio) {
      onStartManualTranscription();
    } else {
      onBeginRecording(true);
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
    onBeginRecording(true);
  }
</script>

{#snippet microphoneIcon()}
  <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.65" stroke-linecap="round" aria-hidden="true">
    <rect x="9" y="2" width="6" height="12" rx="3" />
    <path d="M5 10v1a7 7 0 0 0 14 0v-1M12 18v4M9 22h6" />
  </svg>
{/snippet}

<div class="recorder-view">
  <header class="page-header">
    <h1 tabindex="-1" id="recorder-heading" bind:this={pageHeading}>Recorder</h1>
    {#if providerLabel}
      <ControlButton label={"Transcription settings for " + providerLabel} on:click={onOpenSettings}>
        {providerLabel}
        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="m6 4 4 4-4 4" />
        </svg>
      </ControlButton>
    {/if}
  </header>

  <section class="document" aria-labelledby="transcript-heading">
    <header class="document-header">
      <h2 id="transcript-heading">Transcript</h2>
      {#if recordingSession}
        <div class="recording-status">
          <meter
            aria-label="Microphone input level"
            min="0"
            max="100"
            value={Math.round(100 * Math.sqrt(Math.max(0, Math.min(1, (activeStatus?.inputPeak ?? 0) / 32768))))}
          ></meter>
          <span class="recording-dot" aria-hidden="true"></span>
          <h3>Recording</h3>
          <time class="timer" aria-label="Elapsed time">{formatTimer(elapsedMs)}</time>
        </div>
      {:else if showTranscript}
        <ControlButton variant="primary" disabled={isCopying || editedText.trim() === ""} on:click={copyEditedText}>
          Copy text
        </ControlButton>
      {/if}
    </header>

    <textarea
      aria-labelledby="transcript-heading"
      value={fieldText}
      readonly={!showTranscript}
      aria-describedby={showPreviewPaused ? "live-transcript-status" : undefined}
      bind:this={transcriptField}
      spellcheck="false"
      placeholder={showTranscript ? "Edit transcript" : fieldPlaceholder}
      on:input={(event) => {
        onEditTranscript(event.currentTarget.value);
        copyError = "";
      }}
    ></textarea>

    {#if showTranscript}
      <footer class="document-footer">
        <div class="metadata">
          {#if transcriptProviderLabel}<span>{transcriptProviderLabel}</span>{/if}
          {#if transcriptLanguage}<span>{transcriptLanguage}</span>{/if}
          {#if transcriptDuration !== null}<span>{formatTimer(transcriptDuration)}</span>{/if}
        </div>
        <div class="copy-feedback" aria-live="polite">
          {#if lastCopiedText === editedText}Copied to clipboard{/if}
        </div>
      </footer>
      {#if copyError}<p class="error-note" role="alert">{copyError}</p>{/if}
    {:else if showPreviewPaused}
      <p id="live-transcript-status" class="notice live-status" role="status">
        Live transcription paused. Stop to transcribe the full recording.
      </p>
    {/if}

    {#if confirmRecordAgain && setup.kind === "ready"}
      <section class="confirmation" aria-label="Start a new recording">
        <p>{canRetryLocalSteps
          ? "This transcript has unfinished local save steps."
          : "A new recording will close this transcript and its current edits."}</p>
        <div>
          <ControlButton on:click={() => (confirmRecordAgain = false)}>Keep editing</ControlButton>
          <ControlButton variant="primary" disabled={!canStartRecording || isCopying} on:click={recordAgain}>
            Start new recording
          </ControlButton>
        </div>
      </section>
    {/if}

    <div class="capture">
      {#if isRunningTranscription}
        <h2 class="capture-status" role="status">{isRetryingLocal ? "Finishing local save" : "Transcribing"}</h2>
      {:else if hasTranscribableRecordedAudio && !showTranscript && !recordingSession}
        <h2 class="capture-status">Recorded audio</h2>
      {/if}

      {#if showCaptureAction}
        <button
          class="capture-action"
          class:active={recordingSession !== null}
          type="button"
          aria-label={actionAccessibleLabel}
          aria-disabled={!actionEnabled}
          disabled={!actionEnabled && recordingCommand === null && !isRunningTranscription}
          bind:this={captureButton}
          on:click={activateRecorder}
        >
          <span class="mic-mark" aria-hidden="true">
            {#if recordingSession}
              <svg width="20" height="20" viewBox="0 0 20 20" fill="currentColor">
                <rect x="4" y="4" width="12" height="12" rx="2.5" />
              </svg>
            {:else}
              {@render microphoneIcon()}
            {/if}
          </span>
          {actionLabel}
        </button>
      {/if}

      {#if (recordingSession || (hasTranscribableRecordedAudio && !showTranscript)) && !isRunningTranscription}
        <ControlButton disabled={!canDiscardRecording} on:click={onDiscardRecording}>Discard recording</ControlButton>
      {/if}

      {#if !recordingSession && !isRunningTranscription && setup.kind !== "ready"}
        <div class="setup-controls">
          {#if setup.kind === "installing"}
            <h2 class="capture-status">Installing {setup.modelLabel}</h2>
            <div class="install-progress">
              <progress aria-label="Whisper model download" value={setup.percent} max="100"></progress>
              <span role="status">{setup.percent === 100 ? "Verifying model…" : setup.percent + "%"}</span>
            </div>
          {:else if setup.kind === "checking"}
            <h2 class="capture-status" role="status">Preparing transcription</h2>
          {:else if setup.kind === "install"}
            {@const model = setup}
            <h2 class="capture-status">Set up transcription</h2>
            <p class="notice">Install {model.modelLabel} to start recording.</p>
            <button class="install-button" type="button" bind:this={setupButton}
              on:click={() => installModel(model.modelId, model.sizeBytes)}>
              Install {model.modelLabel}
            </button>
            <p class="notice">{Math.round(model.sizeBytes / 1_000_000)} MB · Runs on your device</p>
            {#if model.error}<p class="error-note" role="alert">{model.error}</p>{/if}
          {:else}
            <h2 class="capture-status">Set up transcription</h2>
            <ControlButton on:click={onOpenSettings}>Open transcription settings</ControlButton>
          {/if}
        </div>
      {/if}

      {#if recordingSession}
        <footer class="metadata">
          <span>{recordingSession.inputDeviceName}</span>
          <span>{formatTimer(recordingSession.maxDurationMs)} max</span>
        </footer>
      {:else if hasTranscribableRecordedAudio && recordedAudio && !isRunningTranscription && !showTranscript}
        <footer class="metadata">
          <span>{recordedAudio.inputDeviceName}</span>
          {#if recordedAudio.durationMs !== null}<span>{formatTimer(recordedAudio.durationMs)}</span>{/if}
        </footer>
      {:else if setup.kind === "ready" && !isRunningTranscription && !showTranscript}
        <footer class="metadata">
          {#if microphoneLabel}<span>{microphoneLabel}</span>{/if}
          {#if canStartRecording && shortcutTokens.length > 0}
            <span class="shortcut" role="group" aria-label={"Recording shortcut " + shortcutTokens.join(" ")}>
              <ShortcutKeys tokens={shortcutTokens} />
            </span>
          {/if}
        </footer>
      {/if}
    </div>
  </section>

  <div class="details">
    {#if workflowError}<p class="error-note" role="alert">{workflowError}</p>{/if}
    {#if hasTranscribableRecordedAudio && recordedAudio?.limitReached && !isRunningTranscription}
      <p class="notice" role="status">
        Recording stopped at the {recordedAudio.limitReason === "fileSize" ? "file size" : "time"} limit.
        The audio is ready to transcribe.
      </p>
    {/if}
    {#if !recordingSession && !isRunningTranscription && microphoneMessage}
      <p class="notice" role="status">{microphoneMessage}</p>
    {/if}
    {#if !isRunningTranscription && providerError}
      <p class="error-note" role="alert">{providerError}</p>
    {/if}
    {#if showTranscript && hasTranscribableRecordedAudio && canRunManualTranscription}
      <ControlButton on:click={onStartManualTranscription}>{manualTranscriptionActionLabel}</ControlButton>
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
          {#if recordedAudio.limitReached}
            <div><dt>Limit reached</dt><dd>{recordedAudio.limitReason === "fileSize" ? "File size" : "Recording duration"}</dd></div>
          {/if}
        </dl>
      </details>
    {/if}
  </div>
</div>

<style>
  .recorder-view {
    box-sizing: border-box;
    width: 100%;
    min-height: 100%;
    padding: clamp(1rem, 3vw, 2rem);
    display: flex;
    flex-direction: column;
    gap: clamp(0.75rem, 2vh, 1.25rem);
    background: var(--detail-canvas);
  }

  h1, h2, h3, p { margin: 0; }
  h1 { font-size: 1.2rem; font-weight: 640; letter-spacing: -0.025em; }
  h2 { font-size: 0.95rem; font-weight: 600; }

  .page-header, .document-header, .document-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
  }

  .page-header :global(button) {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }

  .document, .details {
    width: min(100%, 46rem);
    margin-inline: auto;
  }

  .document {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .document-header {
    min-height: var(--control-height);
    margin-block-end: 0.55rem;
  }

  textarea {
    box-sizing: border-box;
    width: 100%;
    height: clamp(10rem, 39vh, 28rem);
    padding: clamp(0.85rem, 2.4vw, 1.35rem);
    resize: vertical;
    scrollbar-gutter: stable;
    border: 1px solid var(--control-border);
    border-radius: var(--control-radius);
    background: var(--control-surface);
    color: var(--ink);
    font: inherit;
    font-size: 1.05rem;
    line-height: 1.6;
    outline-offset: -2px;
  }

  textarea::placeholder { color: var(--muted); opacity: 1; }
  textarea:read-only { resize: none; }
  .document-footer { padding-block: 0.55rem 0; }
  .copy-feedback { color: var(--success); font-size: 0.82rem; }

  .recording-status, .metadata {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 0.36rem 0.55rem;
    color: var(--muted);
    font-size: 0.82rem;
    overflow-wrap: anywhere;
  }

  .recording-status h3 { font: inherit; color: var(--ink); }
  .recording-dot { width: 0.45rem; height: 0.45rem; border-radius: 50%; background: var(--danger); }
  .timer { min-width: 2.6em; font-variant-numeric: tabular-nums; }
  meter { width: 2.5rem; height: 0.5rem; }
  meter::-webkit-meter-optimum-value { background: var(--switch-on); }
  meter::-moz-meter-bar { background: var(--switch-on); }
  .metadata { font-size: 0.78rem; }
  .metadata span:not(:first-child):not(.shortcut)::before { content: "·"; margin-inline-end: 0.55rem; }

  .capture {
    display: grid;
    justify-items: center;
    gap: 0.55rem;
    margin-block-start: clamp(0.8rem, 2.6vh, 1.4rem);
    text-align: center;
  }

  .capture-action {
    display: grid;
    justify-items: center;
    gap: 0.43rem;
    padding: 0.18rem 0.5rem;
    border-radius: var(--control-radius);
    font-size: 0.875rem;
    font-weight: 600;
  }

  .mic-mark {
    display: grid;
    place-items: center;
    width: clamp(3rem, 9vh, 3.65rem);
    aspect-ratio: 1;
    border: 1px solid transparent;
    border-radius: 50%;
    background: var(--ink);
    color: var(--canvas);
  }

  .mic-mark svg { width: 1.35rem; height: 1.35rem; }
  .capture-action:hover:not([aria-disabled="true"]) .mic-mark { background: var(--muted); }
  .capture-action.active .mic-mark,
  .capture-action.active:hover:not([aria-disabled="true"]) .mic-mark {
    border-color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, var(--control-surface));
    color: var(--danger);
  }
  .capture-action[aria-disabled="true"] { opacity: 0.55; cursor: default; }

  .capture-status { font-size: 0.91rem; }
  .setup-controls { display: grid; justify-items: center; gap: 0.5rem; }
  .install-button {
    padding: 0.35rem 0.75rem;
    border-radius: var(--control-radius);
    background: var(--ink);
    color: var(--canvas);
    font-size: 0.875rem;
    font-weight: 600;
  }
  .install-button:hover { background: var(--muted); }
  .install-progress { display: flex; align-items: center; flex-wrap: wrap; gap: 0.7rem; font-size: 0.8rem; color: var(--muted); }
  .install-progress progress { width: min(12rem, 43vw); height: 0.55rem; accent-color: var(--switch-on); }

  .confirmation {
    display: grid;
    gap: 0.55rem;
    margin-block-start: 0.55rem;
    padding: 0.8rem 1rem;
    border-radius: var(--control-radius);
    background: var(--control-surface);
    font-size: 0.85rem;
  }
  .confirmation div { display: flex; flex-wrap: wrap; gap: 0.5rem; }

  .details { display: grid; justify-items: start; gap: 0.6rem; }
  .details:empty { display: none; }
  .notice, .error-note, .warnings, details { font-size: 0.83rem; line-height: 1.5; }
  .notice, details { color: var(--muted); }
  .error-note, .warnings { color: var(--danger); }
  .live-status, .document .error-note { margin-block-start: 0.5rem; }
  .warnings { padding-inline-start: 1.2rem; margin: 0; }
  dl { display: flex; flex-wrap: wrap; gap: 0.75rem 1rem; margin: 0.45rem 0 0; }
  dt { font-size: 0.75rem; }
  dd { margin: 0; overflow-wrap: anywhere; color: var(--ink); }
</style>
