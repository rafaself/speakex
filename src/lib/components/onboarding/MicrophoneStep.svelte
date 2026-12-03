<script lang="ts">
  import { tick } from "svelte";
  import { formatDuration } from "$lib/features/home/presenters";
  import type { RecorderWorkspace } from "$lib/features/recording/workspace";
  import type { SettingsWorkspace } from "$lib/features/settings/workspace";
  import { copyTranscript } from "$lib/native/transcription";
  import AudioMeter from "./AudioMeter.svelte";

  export let recorder: RecorderWorkspace;
  export let settings: SettingsWorkspace;
  export let onTestCompleted: () => void;

  const view = recorder.view;
  const settingsView = settings.view;
  let copying = false;
  let clipboardStatus = "";
  let resultRegion: HTMLElement;

  $: ({ props, microphone, systemDefaultInput } = $view);
  $: snapshot = props.recordingSession && props.recordingStatus?.activeSessionId === props.recordingSession.id
    ? props.recordingStatus
    : null;
  $: isRecording = props.recordingSession !== null && props.recordingCommand === null &&
    (!snapshot || snapshot.phase === "recording");
  $: captureBusy = props.recordingCommand !== null || props.isRunningTranscription || props.recordingSession !== null;
  $: transcript = !captureBusy && props.transcript?.text.trim() ? props.transcript.text : "";
  $: canRetry = props.canRunManualTranscription && props.hasTranscribableRecordedAudio;
  $: durationMs = props.recordingCommand === "starting" ? 0
    : snapshot?.elapsedMs ?? props.transcript?.durationMs ?? props.recordedAudio?.durationMs ?? 0;
  $: actionDisabled = isRecording ? !props.canConfirmRecordingAndTranscribe
    : captureBusy || $settingsView.isSaving || (!canRetry && !props.canStartRecording);
  $: status = props.recordingCommand === "starting" || snapshot?.phase === "starting" ? "Preparing microphone…"
    : props.recordingCommand === "cancelling" || snapshot?.phase === "cancelling" ? "Discarding recording…"
    : props.recordingCommand === "stopping" || snapshot?.phase === "stopping" ? "Processing audio…"
    : props.isRunningTranscription ? "Transcribing your recording…"
    : isRecording ? "Microphone active"
    : transcript ? "Transcription complete"
    : props.workflowError ? "Microphone off"
    : props.hasTranscribableRecordedAudio ? "Recording ready to transcribe"
    : "Microphone off";
  $: inputValue = $settingsView.props.settingsDraft.selectedMicrophone === "default"
    ? "default" : microphone.selectedMicrophoneValue;
  $: if (transcript) void showResult();

  async function showResult() {
    onTestCompleted();
    await tick();
    resultRegion?.scrollIntoView?.({ block: "nearest" });
  }

  function record() {
    if (actionDisabled) return;
    clipboardStatus = "";
    if (isRecording) void recorder.actions.onConfirmRecordingAndTranscribe();
    else if (canRetry && !transcript) void recorder.actions.onStartManualTranscription();
    else void recorder.actions.onBeginRecording();
  }

  async function copy(text: string) {
    if (copying) return;
    copying = true;
    try {
      await copyTranscript(text);
      if (text === transcript) clipboardStatus = "Copied to clipboard";
    } catch {
      if (text === transcript) clipboardStatus = "Couldn’t copy the transcript. You can select and copy the text.";
    } finally {
      copying = false;
    }
  }
</script>

<div class="ob-field">
  <label for="onboarding-microphone">Input device</label>
  <select id="onboarding-microphone" value={inputValue}
    disabled={captureBusy || $settingsView.isLoading || microphone.recordingInputOptions.length === 0}
    onchange={(event) => settings.actions.onUpdateMicrophone(event.currentTarget.value)}>
    {#if microphone.recordingInputOptions.length === 0}
      <option value={inputValue}>No input available</option>
    {:else}
      <option value="default">{systemDefaultInput ? `System default · ${systemDefaultInput}` : "System default"}</option>
      {#each microphone.recordingInputOptions as input (input.value)}
        {#if input.value !== "default"}
          <option value={input.value}>{input.label}</option>
        {/if}
      {/each}
    {/if}
  </select>
  {#if props.microphoneMessage || microphone.recordingInputOptions.length === 0}
    <div class="retry-row">
      <p class="ob-note" role="status">{props.microphoneMessage || microphone.recordingDevicesStatusMessage}</p>
      {#if !captureBusy}
        <button class="ob-button quiet" type="button" onclick={recorder.refreshMicrophones}>Refresh</button>
      {/if}
    </div>
  {/if}
  {#if $settingsView.settingsError}
    <p class="onboarding-error" role="alert">{$settingsView.settingsError}</p>
  {/if}
</div>

<div class="capture-test">
  <AudioMeter active={isRecording} peak={snapshot?.inputPeak ?? null} />
  <div class="timer-row">
    <span class="mic-dot" class:recording={isRecording} aria-hidden="true"></span>
    <span class="time" class:timing={isRecording}>{formatDuration(Math.floor(durationMs / 1000) * 1000)}</span>
  </div>
  <span class="capture-status" aria-live="polite">{status}</span>
  <div class="capture-controls">
    <button class="ob-button primary recording-button" type="button" class:recording={isRecording}
      disabled={!captureBusy && actionDisabled} aria-disabled={actionDisabled}
      onclick={record}>
      <span class="record-glyph" aria-hidden="true"></span>
      {#if isRecording}
        Stop and transcribe
      {:else if captureBusy}
        {props.isRunningTranscription ? "Transcribing…" : "Please wait…"}
      {:else if transcript}
        Record again
      {:else if canRetry}
        {props.manualTranscriptionActionLabel}
      {:else}
        Start recording
      {/if}
    </button>
    {#if props.canDiscardRecording && (captureBusy || (!transcript && props.hasTranscribableRecordedAudio))}
      <button class="ob-button quiet" type="button" onclick={recorder.actions.onDiscardRecording}>Discard test</button>
    {/if}
  </div>
</div>

{#if props.workflowError}
  <p class="onboarding-error" role="alert">{props.workflowError}</p>
  {#if /permission|access denied|not authorized/iu.test(props.workflowError)}
    <p class="ob-note">Allow microphone access in your system privacy settings, then try again.</p>
  {/if}
{:else if !$settingsView.readyProvider && !$settingsView.isLoading}
  <p class="onboarding-error" role="alert">Transcription setup needs attention. Go back to check your provider or model.</p>
{/if}

{#if transcript}
  <section class="transcript" aria-label="Your transcript" bind:this={resultRegion}>
    <div class="transcript-heading">
      <strong><span aria-hidden="true">✓</span> Your transcript</strong>
      <button class="ob-button quiet" type="button" disabled={copying} onclick={() => copy(transcript)}>Copy text</button>
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (The scrollable transcript needs a keyboard focus target.) -->
    <div class="transcript-text" role="region" aria-label="Transcript text" tabindex="0">{transcript}</div>
    {#if props.canRetryLocalSteps}
      <button class="ob-button quiet" type="button" onclick={recorder.actions.onStartManualTranscription}>
        {props.manualTranscriptionActionLabel}
      </button>
    {/if}
    <div class="sr-only" aria-live="polite">{clipboardStatus}</div>
    {#if clipboardStatus}<span aria-hidden="true" class="ob-note">{clipboardStatus}</span>{/if}
  </section>
{:else if !captureBusy && !props.workflowError}
  <p class="ob-note test-hint">Say a short sentence, then stop to see your transcript here.</p>
{/if}

{#if props.outcomeWarnings.length > 0}
  <ul class="warnings" aria-label="Transcription warnings">
    {#each props.outcomeWarnings as warning}<li>{warning}</li>{/each}
  </ul>
{/if}

<style>
  .retry-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .capture-test { display: grid; justify-items: center; }
  .timer-row { display: flex; align-items: center; gap: 0.5rem; }
  .time {
    font: 500 1rem/1.35 ui-monospace, "SFMono-Regular", Consolas, monospace;
    font-variant-numeric: tabular-nums;
    opacity: 0.72;
    transition: opacity var(--ob-fast);
  }
  .time.timing { opacity: 1; }
  .mic-dot { width: 0.4rem; height: 0.4rem; border-radius: 50%; background: var(--muted); opacity: 0.5; }
  .mic-dot.recording { background: var(--danger); opacity: 1; animation: recording-pulse 1.45s ease-in-out infinite; }
  .capture-status { font-size: 0.75rem; color: var(--muted); margin-top: 0.2rem; }
  .capture-controls { display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 0.45rem; margin-top: 0.8rem; }
  .recording-button { min-inline-size: 10.9rem; }
  .record-glyph { width: 0.55rem; height: 0.55rem; border-radius: 50%; background: currentColor; transition: border-radius var(--ob-fast); }
  .recording .record-glyph { border-radius: 0.13rem; }
  .test-hint { text-align: center; }
  .transcript {
    border-top: 1px solid var(--line);
    padding-top: 0.45rem;
    animation: appear 215ms var(--ob-ease) both;
  }
  .transcript-heading { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; }
  .transcript-heading strong { font-size: 0.875rem; font-weight: 600; }
  .transcript-heading strong span { color: var(--success); margin-inline-end: 0.3rem; }
  .transcript-text {
    margin: 0.2rem 0;
    padding-inline: 0.1rem;
    max-block-size: 7rem;
    overflow: auto;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    font-size: 0.94rem;
    line-height: 1.5;
  }
  .warnings { margin: 0; padding-inline-start: 1rem; color: var(--warning); font-size: 0.82rem; }
  @keyframes appear { from { opacity: 0; transform: translateY(5px); } }
  @keyframes recording-pulse { 50% { opacity: 0.55; } }
  @media (prefers-reduced-motion: reduce) {
    .mic-dot.recording, .transcript { animation: none; }
    .time, .record-glyph { transition: none; }
  }
</style>
