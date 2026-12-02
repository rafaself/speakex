<script lang="ts">
  import { formatFileName } from "$lib/features/home/presenters";
  import { getRecordingShortcutDisplayTokens } from "$lib/features/shortcut/presenter";
  import type { ActiveRecordingSession, RecordingStatus } from "$lib/native/recording";
  import { copyTranscript, type Transcript } from "$lib/native/transcription";
  import type { RecordedAudioMetadata } from "$lib/types/app-shell";
  import LiveWaveform from "../ui/LiveWaveform.svelte";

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
  export let providerMessage: string;
  export let providerError: string;
  export let recordingShortcut: string | null;
  export let onBeginRecording: () => void;
  export let onDiscardRecording: () => void;
  export let onConfirmRecordingAndTranscribe: () => void;
  export let onStartManualTranscription: () => void;
  export let onOpenSettings: () => void;

  let lastCopiedText: string | null = null;
  let isCopying = false;
  let copyError = "";
  let confirmRecordAgain = false;

  $: shortcutTokens = getRecordingShortcutDisplayTokens(recordingShortcut);
  $: activeStatus = recordingSession && recordingStatus?.activeSessionId === recordingSession.id
    ? recordingStatus
    : null;
  $: elapsedMs = activeStatus?.elapsedMs ?? 0;
  $: transcriptDuration = transcript?.durationMs ?? recordedAudio?.durationMs ?? null;
  $: displayedDuration = recordingSession
    ? elapsedMs
    : hasTranscribableRecordedAudio || isRunningTranscription ? transcriptDuration ?? 0 : 0;
  $: showTranscript = transcript !== null && recordingSession === null && !isRunningTranscription;
  $: if (recordingSession) {
    confirmRecordAgain = false;
    lastCopiedText = null;
    copyError = "";
  }
  $: actionLabel = recordingCommand === "starting"
    ? "Starting recording…"
    : recordingCommand === "stopping"
      ? "Stopping recording…"
      : recordingCommand === "cancelling"
        ? "Discarding recording…"
        : recordingSession
          ? transcriptionProviderOnStop ? "Stop and transcribe" : "Stop recording"
          : isRunningTranscription
            ? isRetryingLocal ? "Saving locally…" : "Transcribing…"
            : hasTranscribableRecordedAudio
              ? manualTranscriptionActionLabel
              : "Start recording";
  $: actionAccessibleLabel = recordingSession && recordingCommand === null && transcriptionProviderOnStop
    ? actionLabel + " with " + transcriptionProviderOnStop
    : actionLabel;
  $: actionEnabled = recordingCommand === null && !isRunningTranscription &&
    (recordingSession
      ? canConfirmRecordingAndTranscribe
      : hasTranscribableRecordedAudio ? canRunManualTranscription : canStartRecording);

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

<div class="recorder-view">
  <header class="page-header">
    <h1>Recorder</h1>
  </header>

  {#if showTranscript && transcript}
    <section class="document" aria-labelledby="transcript-heading">
      <header class="document-header">
        <h2 id="transcript-heading">Transcript</h2>
        <div class="document-actions">
          <button class="secondary" type="button" disabled={!canStartRecording || isCopying} on:click={recordAgain}>
            {recordingCommand === "starting" ? "Starting recording…" : "Record again"}
          </button>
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

      {#if confirmRecordAgain}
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
      </footer>
      {#if copyError}<p class="error-note" role="alert">{copyError}</p>{/if}
    </section>
  {:else}
    <div class="capture-space">
      <section class="capture" class:active={recordingSession !== null} aria-labelledby="capture-heading">
        <div class="capture-heading">
          {#if recordingSession}
            <h2 id="capture-heading"><span class="recording-dot"></span>Recording</h2>
          {:else if isRunningTranscription}
            <h2 id="capture-heading" role="status">{isRetryingLocal ? "Finishing local save" : "Transcribing"}</h2>
          {:else if hasTranscribableRecordedAudio}
            <h2 id="capture-heading">Recorded audio</h2>
          {:else}
            <h2 id="capture-heading">{microphoneLabel ? "Ready to record" : "Waiting for microphone"}</h2>
          {/if}
        </div>

        <div class="signal">
          <p class="timer" aria-label={recordingSession ? "Elapsed time" : "Recording duration"}>
            {formatTimer(displayedDuration)}
          </p>
          <div class="meter">
            {#if recordingSession}
              <LiveWaveform sessionId={recordingSession.id} snapshot={activeStatus} />
            {:else}
              <div class="meter-baseline" aria-hidden="true"></div>
            {/if}
          </div>
        </div>

        <div class="capture-actions">
          <button class="primary capture-action" type="button" aria-label={actionAccessibleLabel}
            on:click={activateRecorder} disabled={!actionEnabled}>
            {#if recordingSession}
              <svg width="15" height="15" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                <rect x="3" y="3" width="10" height="10" rx="2" />
              </svg>
            {:else if !hasTranscribableRecordedAudio && !isRunningTranscription}
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                <rect x="9" y="2" width="6" height="12" rx="3" />
                <path d="M5 10v1a7 7 0 0 0 14 0v-1M12 18v4M9 22h6" />
              </svg>
            {/if}
            <span>{actionLabel}</span>
          </button>

          <div class="capture-secondary">
            {#if (recordingSession || hasTranscribableRecordedAudio) && !isRunningTranscription}
              <button class="quiet danger" type="button" disabled={!canDiscardRecording} on:click={onDiscardRecording}>
                Discard recording
              </button>
            {:else if shortcutTokens.length > 0 && !isRunningTranscription}
              <span class="shortcut" aria-label={"Recording shortcut " + shortcutTokens.join(" ")}>
                {#each shortcutTokens as token}<kbd>{token}</kbd>{/each}
              </span>
            {/if}
          </div>
        </div>

        <footer class="capture-footer metadata">
          {#if recordingSession}
            <span>{recordingSession.inputDeviceName}</span>
            {#if transcriptionProviderOnStop}<span>{transcriptionProviderOnStop}</span>{/if}
            {#if activeStatus?.maxDurationMs}
              <span>{formatTimer(activeStatus.maxDurationMs)} max</span>
            {/if}
          {:else if hasTranscribableRecordedAudio && recordedAudio}
            <span>{recordedAudio.inputDeviceName}</span>
            {#if providerLabel}<span>{providerLabel}</span>{/if}
          {:else}
            {#if microphoneLabel}<span>{microphoneLabel}</span>{/if}
            {#if providerLabel}<span>{providerLabel}</span>{/if}
          {/if}
        </footer>
      </section>
    </div>
  {/if}

  <div class="details">
    {#if workflowError}<p class="error-note" role="alert">{workflowError}</p>{/if}
    {#if hasTranscribableRecordedAudio && recordedAudio?.limitReached && !isRunningTranscription}
      <p class="notice" role="status">Recording stopped at the time limit. The audio is ready to transcribe.</p>
    {/if}
    {#if !recordingSession && !isRunningTranscription && microphoneMessage}
      <p class="notice" role="status">{microphoneMessage}</p>
    {/if}
    {#if !isRunningTranscription && providerError}
      <p class="error-note" role="alert">{providerError}</p>
    {:else if !isRunningTranscription && providerMessage}
      <p class="notice">
        {providerMessage} <button class="link-button" type="button" on:click={onOpenSettings}>Settings</button>.
      </p>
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
</div>

<style>
  .recorder-view {
    box-sizing: border-box;
    width: min(100%, 850px);
    min-height: 100%;
    margin-inline: auto;
    padding: clamp(1rem, 3.5vw, 2.7rem);
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  h1, h2, p { margin: 0; }
  h1 { font-size: 1.3rem; font-weight: 660; letter-spacing: -0.02em; }
  h2 { font-size: 1rem; font-weight: 620; letter-spacing: -0.012em; }

  .capture-space {
    margin-top: clamp(0rem, 4vh, 2.5rem);
    display: grid;
    align-items: center;
    justify-items: center;
  }

  .capture, .document {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    border-radius: 1rem;
    border: 1px solid var(--line);
    background: var(--surface);
  }

  .capture {
    max-width: 36rem;
    margin: 0.6rem 0;
    display: grid;
    justify-items: center;
    text-align: center;
    padding: 1.6rem clamp(0.65rem, 4vw, 2.4rem) 0;
    background: radial-gradient(ellipse at 50% 10%, var(--selected) 0, transparent 72%), var(--surface);
  }

  .capture-heading, .capture-heading h2 {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.48rem;
    min-height: 1.45rem;
  }

  .recording-dot {
    width: 0.45rem;
    height: 0.45rem;
    border-radius: 100%;
    background: var(--accent);
    box-shadow: 0 0 0 0.23rem var(--selected);
  }

  .signal { width: min(100%, 25rem); margin: 1.55rem 0 1.25rem; }
  .timer {
    font: 500 clamp(2.75rem, 8vw, 4.25rem)/1 ui-monospace, "SF Mono", Consolas, monospace;
    letter-spacing: -0.085em;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
    padding-inline-end: 0.085em;
  }

  .active .timer { color: var(--ink); }
  .meter { height: 3.35rem; display: grid; align-items: center; margin-top: 0.85rem; }
  .meter-baseline {
    height: 4px;
    border-radius: 4px;
    background: radial-gradient(circle closest-side, var(--field-border) 90%, transparent) 50% 0 / 11px 4px repeat-x;
  }

  .capture-actions { display: grid; gap: 0.55rem; justify-items: center; width: 100%; }
  .capture-secondary {
    height: 2.1rem;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .capture-footer {
    margin-top: 1rem;
    border-top: 1px solid var(--line);
    width: 100%;
    min-height: 3.125rem;
    justify-content: center;
  }

  .metadata {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem 0.6rem;
    padding-block: 0.65rem;
    box-sizing: border-box;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .metadata span:not(:first-child)::before {
    content: "·";
    margin-right: 0.6rem;
    color: var(--muted);
  }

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
    border-radius: 0.52rem;
    font-weight: 640;
    font-size: 0.85rem;
  }

  .primary { background: var(--accent); color: var(--on-accent); }
  .primary:hover:not(:disabled) { background: var(--accent-hover); }
  .capture-action { box-sizing: border-box; width: min(100%, 19rem); min-height: 2.9rem; }
  .secondary { border: 1px solid var(--field-border); background: var(--field); }
  .secondary:hover:not(:disabled) { background: var(--hover); }
  .quiet { min-height: 2rem; color: var(--muted); font-weight: 530; }
  .danger:hover:not(:disabled) { color: var(--danger); }
  :is(.primary, .secondary, .quiet):disabled { opacity: 0.48; }

  .document { display: flex; flex-direction: column; overflow: hidden; flex: 1; }
  .document-header, .document-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.65rem;
    flex-wrap: wrap;
    padding: 0.8rem clamp(0.8rem, 3vw, 1.5rem);
  }

  .document-header { border-bottom: 1px solid var(--line); }
  .document-footer { border-top: 1px solid var(--line); min-height: 3rem; }
  .document-actions, .confirmation div { display: flex; flex-wrap: wrap; gap: 0.5rem; }

  textarea {
    box-sizing: border-box;
    width: 100%;
    flex: 1 1 18rem;
    min-height: 12rem;
    border: 0;
    border-radius: 0;
    resize: vertical;
    padding: 1.35rem clamp(0.8rem, 3vw, 1.5rem);
    background: var(--field);
    color: var(--ink);
    font-family: inherit;
    font-size: 1rem;
    line-height: 1.8;
    outline-offset: -2px;
  }

  .copy-feedback { color: var(--accent); font-size: 0.82rem; }
  .document .error-note { margin: 0 1rem 1rem; }
  .confirmation {
    padding: 0.8rem 1rem;
    background: var(--field);
    color: var(--ink);
    display: grid;
    gap: 0.55rem;
    font-size: 0.85rem;
  }

  .details { display: grid; justify-items: start; gap: 0.6rem; }
  .details:empty { display: none; }
  .notice, .error-note, .warnings, details { font-size: 0.85rem; line-height: 1.5; }
  .notice, details { color: var(--muted); }
  .error-note, .warnings { color: var(--danger); }
  .warnings { padding-inline-start: 1.2rem; margin: 0; }
  .link-button { color: var(--accent); padding: 0; text-decoration: underline; text-underline-offset: 0.17em; }
  dl { display: flex; flex-wrap: wrap; gap: 0.75rem 1rem; margin: 0.45rem 0 0; }
  dt { font-size: 0.75rem; }
  dd { margin: 0; overflow-wrap: anywhere; color: var(--ink); }

  @media (max-width: 450px) {
    .document-header { align-items: flex-start; flex-direction: column; }
    .signal { margin-block: 1rem; }
    .capture { padding-top: 1.1rem; }
  }
</style>
