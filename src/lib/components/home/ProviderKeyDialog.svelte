<script lang="ts">
  import { onMount } from "svelte";
  import type { ProviderKeyView } from "$lib/features/settings/workspace";
  import ProviderApiKeyInput from "../ui/ProviderApiKeyInput.svelte";

  export let providerLabel: string;
  export let state: ProviderKeyView;
  export let onEdit: (value: string) => void;
  export let onSave: () => Promise<void>;
  export let onClose: () => void;

  let dialog: HTMLDialogElement;
  $: busy = state.isProviderSetupBusy;
  $: canSave = !busy && state.providerApiKeyDraft.trim().length > 0;

  onMount(() => {
    const element = dialog;
    element.showModal();
    element.querySelector("input")?.focus();
    return () => {
      if (element.open) element.close();
    };
  });

  function dismiss(event: Event) {
    event.preventDefault();
    if (!busy) onClose();
  }
</script>

<dialog bind:this={dialog} aria-labelledby="recorder-provider-title" on:cancel={dismiss}>
  <form on:submit|preventDefault={() => { if (canSave) void onSave(); }}>
    <h2 id="recorder-provider-title">Configure {providerLabel}</h2>
    <div class="key">
      <label for="recorder-provider-key">{providerLabel} API key</label>
      <ProviderApiKeyInput
        id="recorder-provider-key"
        {providerLabel}
        value={state.providerApiKeyDraft}
        disabled={busy}
        {onEdit}
      />
      <p>SpeakeX stores this key in your system keychain.</p>
    </div>
    {#if state.providerApiKeyStatusMessage}
      <p class:error={!busy} role="status">{state.providerApiKeyStatusMessage}</p>
    {/if}
    <div class="actions">
      <button class="cancel" type="button" disabled={busy} on:click={onClose}>Cancel</button>
      <button class="save" type="submit" disabled={!canSave}>{state.providerApiKeyPrimaryActionLabel}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    box-sizing: border-box;
    width: min(26rem, calc(100% - 2rem));
    max-width: none;
    padding: 1.35rem;
    border: 1px solid var(--line);
    border-radius: 0.9rem;
    background: var(--canvas);
    color: var(--ink);
    box-shadow: var(--menu-shadow);
  }

  dialog::backdrop { background: #0008; }
  form, .key { display: grid; gap: 0.65rem; }
  form { gap: 1.1rem; }
  h2, p { margin: 0; }
  h2 { font-size: 1.28rem; letter-spacing: -0.025em; }
  label { font-size: 0.9rem; font-weight: 600; }
  p { color: var(--muted); font-size: 0.82rem; line-height: 1.5; }
  p.error { color: var(--danger); }

  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 0.5rem; }

  button {
    min-height: 2.5rem;
    padding: 0.4rem 0.9rem;
    border-radius: 999px;
    font-size: 0.88rem;
  }

  .cancel { color: var(--muted); }
  .cancel:hover:not(:disabled) { background: var(--navigation-hover); }
  .save { background: var(--ink); color: var(--canvas); font-weight: 620; }
  .save:hover:not(:disabled) { opacity: 0.86; }
  button:disabled { opacity: 0.48; }
</style>
