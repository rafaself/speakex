<script lang="ts">
  import type { AutoPastePermission } from "$lib/native/settings";
  import type { ExternalTranscriptDelivery } from "$lib/settings/schema";

  export let value: ExternalTranscriptDelivery;
  export let permission: AutoPastePermission | null;
  export let busy: boolean;
  export let triggerId: string | undefined = undefined;
  export let onSelect: (value: ExternalTranscriptDelivery) => void;
  export let onRequestPermission: () => void;

  const label = "Transcript outside SpeakeX";
  const options = [
    { value: "automatic", label: "Insert automatically" },
    { value: "clipboard", label: "Clipboard only" }
  ] as const;
</script>

<div class="delivery">
  <div>
    <div class="title">{label}</div>
    <p>
      {#if value === "clipboard"}
        Your transcript is copied when you stop a shortcut recording. Paste it with Ctrl+V or ⌘V.
      {:else if permission === "native"}
        SpeakeX pastes the transcript when you stop a shortcut recording in another app.
      {:else}
        Local Whisper inserts words as they stabilize while you speak in supported text fields. The full transcript is copied when you stop.
      {/if}
    </p>
    {#if value === "automatic"}
      <div aria-live="polite">
        {#if permission === "requesting"}
          <p>Waiting for your desktop to confirm keyboard access…</p>
        {:else if permission === "needsPermission"}
          <p>Transcripts go to the clipboard until you allow keyboard access.</p>
        {/if}
      </div>
      {#if permission === "needsPermission"}
        <button class="permission" type="button" disabled={busy} on:click={onRequestPermission}>
          Allow keyboard access
        </button>
      {/if}
    {/if}
  </div>
  <fieldset class="control" aria-label={label} disabled={busy}>
    {#each options as option}
      <label class:selected={value === option.value}>
        <input
          id={value === option.value ? triggerId : undefined}
          name={triggerId ?? "onboarding-external-transcript-delivery"}
          type="radio"
          value={option.value}
          checked={value === option.value}
          on:change={() => onSelect(option.value)}
        />
        <span>{option.label}</span>
      </label>
    {/each}
  </fieldset>
</div>

<style>
  .delivery {
    display: flex;
    align-items: start;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.65rem 1.5rem;
  }

  .delivery > :first-child { flex: 1 1 15rem; }
  .title { color: var(--ink); font-size: 0.94rem; font-weight: 600; line-height: 1.4; }
  p { margin: 0.25rem 0 0; color: var(--muted); font-size: 0.83rem; line-height: 1.5; }
  .control {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem;
    min-width: 0;
    max-width: 100%;
    margin: 0;
    padding: 0.2rem;
    border: 1px solid var(--field-border);
    border-radius: 0.6rem;
    background: var(--canvas);
  }

  .control label {
    position: relative;
    padding: 0.35rem 0.55rem;
    border-radius: 0.4rem;
    color: var(--muted);
    font-size: 0.83rem;
    cursor: pointer;
  }

  .control label.selected { background: var(--selected); color: var(--ink); }
  .control:not(:disabled) label:hover { background: var(--hover); color: var(--ink); }
  .control label:has(:focus-visible) { box-shadow: inset 0 0 0 1px var(--focus); }
  .control:disabled { opacity: 0.5; }
  .control:disabled label { cursor: default; }
  .control input {
    position: absolute;
    opacity: 0;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    cursor: inherit;
  }

  .permission {
    margin-top: 0.4rem;
    padding: 0.45rem 0.65rem;
    border: 1px solid var(--field-border);
    border-radius: 0.5rem;
    background: var(--surface);
    color: var(--ink);
    font-size: 0.83rem;
    font-weight: 600;
  }

  .permission:hover:not(:disabled) { background: var(--hover); }
  .permission:disabled { opacity: 0.45; cursor: default; }
</style>
