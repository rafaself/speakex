<script lang="ts">
  import type { AutoPastePermission } from "$lib/native/settings";
  import type { ExternalTranscriptDelivery } from "$lib/settings/schema";
  import ControlButton from "./ControlButton.svelte";
  import SettingRow from "./SettingRow.svelte";

  export let value: ExternalTranscriptDelivery;
  export let permission: AutoPastePermission | null;
  export let busy: boolean;
  export let triggerId: string | undefined = undefined;
  export let divider = false;
  export let onSelect: (value: ExternalTranscriptDelivery) => void;
  export let onRequestPermission: () => void;

  const label = "Transcript outside SpeakeX";
  const options = [
    { value: "automatic", label: "Insert automatically" },
    { value: "clipboard", label: "Clipboard only" }
  ] as const;

  $: description = value === "clipboard"
    ? "Your transcript is copied when you stop a shortcut recording. Paste it with Ctrl+V or ⌘V."
    : permission === "native"
      ? "SpeakeX pastes the transcript when you stop a shortcut recording in another app."
      : "Local Whisper inserts words as they stabilize while you speak in supported text fields. The full transcript is copied when you stop.";
</script>

<SettingRow {label} {description} {divider}>
  <div slot="help">
    {#if value === "automatic"}
      <div aria-live="polite">
        {#if permission === "requesting"}
          <p>Waiting for your desktop to confirm keyboard access…</p>
        {:else if permission === "needsPermission"}
          <p>Transcripts go to the clipboard until you allow keyboard access.</p>
        {/if}
      </div>
      {#if permission === "needsPermission"}
        <div class="permission">
          <ControlButton disabled={busy} on:click={onRequestPermission}>Allow keyboard access</ControlButton>
        </div>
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
</SettingRow>

<style>
  p { margin: 0.3rem 0 0; color: var(--muted); font-size: 0.875rem; line-height: 1.45; }
  .control {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem;
    min-width: 0;
    margin: 0;
    padding: 0.15rem;
    border: 1px solid var(--control-border);
    border-radius: var(--control-radius);
    background: var(--control-surface);
    text-align: start;
  }

  .control label {
    position: relative;
    padding: 0.25rem 0.48rem;
    border-radius: 0.4rem;
    color: var(--muted);
    font-size: 0.83rem;
    cursor: pointer;
  }

  .control label.selected { background: var(--selected); color: var(--ink); }
  .control:not(:disabled) label:hover { background: var(--control-hover); color: var(--ink); }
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

  .permission { margin-top: 0.5rem; }
</style>
