<script lang="ts">
  import type { Snippet } from "svelte";
  import type { FirstStepsOptions } from "$lib/features/recording/first-steps";
  import { getRecordingShortcutDisplayTokens } from "$lib/features/shortcut/presenter";
  import ShortcutTest from "./ShortcutTest.svelte";

  export let options: FirstStepsOptions;
  export let transcriptionReady: boolean;
  export let providerLabel: string | null;
  export let modelLabel: string | null;
  export let transcriptionControls: Snippet;
  export let microphoneLabel: string;
  export let microphoneMessage: string;
  export let canRecordTest: boolean;
  export let onRecordTest: () => void;
  export let testButton: HTMLButtonElement | undefined = undefined;

  $: shortcutTokens = getRecordingShortcutDisplayTokens(options.shortcut);
  $: transcriptionLabel = [providerLabel, modelLabel].filter(Boolean).join(" · ");
</script>

<section class="first-steps" aria-labelledby="first-steps-heading">
  <header>
    <h2 id="first-steps-heading" tabindex="-1">First steps</h2>
    <p>Set up SpeakeX and record your first transcript.</p>
  </header>

  <ol>
    <li>
      <span class="step-mark" class:done={transcriptionReady} aria-hidden="true"></span>
      <div class="step">
        <h3>Set up transcription</h3>
        {#if transcriptionReady}
          <p role="status">{transcriptionLabel || "Transcription"} ready.</p>
        {:else}
          {@render transcriptionControls()}
        {/if}
      </div>
    </li>
    <li>
      <span class="step-mark" class:done={options.hasTranscript} aria-hidden="true"></span>
      <div class="step">
        <h3>Try a recording</h3>
        {#if options.hasTranscript}
          <p role="status">First transcript complete.</p>
        {:else}
          <p>{microphoneLabel || microphoneMessage || "Checking for a microphone…"}</p>
          {#if microphoneLabel}
            {#if microphoneMessage}<p role="status">{microphoneMessage}</p>{/if}
            {#if transcriptionReady}<p>Say one sentence, then stop to see your transcript.</p>{/if}
          {/if}
          <div class="actions">
            {#if transcriptionReady && microphoneLabel}
              <button class="primary" type="button" disabled={!canRecordTest}
                bind:this={testButton} on:click={onRecordTest}>Record a test</button>
            {/if}
            <button class="quiet" type="button" on:click={options.onOpenAudioSettings}>Change microphone</button>
          </div>
        {/if}
      </div>
    </li>
    <li>
      <span class="step-mark" class:done={options.shortcut !== null} aria-hidden="true"></span>
      <div class="step">
        <h3>Dictate in other apps <span class="optional">Optional</span></h3>
        {#if options.shortcut}
          <div class="keys" aria-label={"Recording shortcut " + shortcutTokens.join(" ")}>
            {#each shortcutTokens as token}<kbd>{token}</kbd>{/each}
          </div>
          <ShortcutTest enabled={options.canTestShortcut} />
          {#if !options.autoPasteEnabled}
            <p>
              Paste the transcript into the active text field when you stop recording.
              {#if options.autoPastePermission !== "native"}
                Your desktop will ask for keyboard permission.
              {/if}
            </p>
            <div class="actions">
              <button class="secondary" type="button" disabled={options.isAutoPasteBusy}
                on:click={options.onEnableAutoPaste}>Enable auto-paste</button>
            </div>
          {:else if options.autoPastePermission === "requesting"}
            <p role="status">Waiting for your desktop to confirm keyboard access…</p>
          {:else if options.autoPastePermission === "needsPermission"}
            <p role="status">Transcripts are copied to the clipboard until you allow keyboard access.</p>
            <div class="actions">
              <button class="secondary" type="button" disabled={options.isAutoPasteBusy}
                on:click={options.onRequestAutoPastePermission}>Allow keyboard access</button>
            </div>
          {:else}
            <p role="status">Auto-paste is enabled.</p>
          {/if}
        {:else}
          <p>Start and stop recording with a shortcut while you work in another app.</p>
          <div class="actions">
            <button class="secondary" type="button" on:click={options.onOpenShortcutSettings}>
              Set up shortcut
            </button>
          </div>
        {/if}
      </div>
    </li>
  </ol>

  <footer>
    <button class="quiet" type="button" on:click={options.onDismiss}>
      {options.hasTranscript ? "Done" : "Set up later"}
    </button>
  </footer>
</section>

<style>
  .first-steps {
    width: min(100%, 42rem);
    margin-inline: auto;
    padding-block: clamp(0.3rem, 2vh, 1rem);
  }

  h2, h3, p, ol { margin: 0; }
  h2 { font-size: clamp(1.6rem, 3.8vw, 2rem); letter-spacing: -0.04em; font-weight: 590; }
  h2:focus { outline-offset: 0.2rem; }
  header { display: grid; gap: 0.3rem; padding-bottom: 1rem; }
  h3 { font-size: 0.94rem; font-weight: 640; }
  p { font-size: 0.85rem; line-height: 1.5; color: var(--muted); overflow-wrap: anywhere; }

  ol { list-style: none; padding: 0; border-block: 1px solid var(--line); }
  li { display: grid; grid-template-columns: 1rem minmax(0, 1fr); gap: 0.8rem; padding: 0.85rem 0; }
  li + li { border-block-start: 1px solid var(--line); }
  .step { display: grid; gap: 0.35rem; justify-items: start; min-width: 0; }
  .step-mark {
    box-sizing: border-box;
    display: grid;
    place-items: center;
    width: 1rem;
    height: 1rem;
    margin-block-start: 0.16rem;
    border: 1px solid var(--field-border);
    border-radius: 50%;
  }
  .step-mark.done { background: var(--ink); border-color: var(--ink); }
  .step-mark.done::before {
    content: "";
    width: 0.47rem;
    height: 0.24rem;
    border: solid var(--canvas);
    border-width: 0 0 1.5px 1.5px;
    transform: translateY(-0.04rem) rotate(-45deg);
  }
  .optional { margin-inline-start: 0.38rem; font-size: 0.78rem; color: var(--muted); font-weight: 450; }
  .actions, .keys { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem 0.45rem; }
  .keys { gap: 0.25rem; }
  kbd {
    padding: 0.12rem 0.32rem;
    border: 1px solid var(--field-border);
    border-radius: 0.28rem;
    background: var(--field);
    font: 500 0.71rem/1.15 ui-monospace, monospace;
  }
  button {
    min-height: 2.1rem;
    padding: 0.3rem 0.7rem;
    border-radius: 0.55rem;
    font-size: 0.83rem;
    font-weight: 570;
  }
  .primary { color: var(--canvas); background: var(--ink); }
  .primary:hover:not(:disabled) { opacity: 0.86; }
  .secondary { border: 1px solid var(--field-border); }
  .secondary:hover:not(:disabled), .quiet:hover:not(:disabled) { background: var(--navigation-hover); }
  .quiet { color: var(--muted); }
  button:disabled { opacity: 0.5; }
  footer { display: flex; justify-content: flex-end; margin-top: 0.4rem; }
</style>
