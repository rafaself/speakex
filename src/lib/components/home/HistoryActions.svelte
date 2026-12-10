<script lang="ts">
  import { tick } from "svelte";

  export let label: string;
  export let disabled = false;
  export let actions: { label: string; run: () => void; destructive?: boolean }[];

  let open = false;
  let opensUp = false;
  let wrapper: HTMLDivElement;
  let trigger: HTMLButtonElement;
  let panel: HTMLDivElement;

  async function toggle() {
    open = !open;
    if (!open) return;

    await tick();
    if (open) {
      const anchor = trigger.getBoundingClientRect();
      opensUp = window.innerHeight - anchor.bottom < panel.offsetHeight + 8 &&
        anchor.top > panel.offsetHeight + 8;
      panel.querySelector("button")?.focus();
    }
  }

  function closeAndFocusTrigger() {
    open = false;
    trigger.focus();
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !open) return;
    event.stopPropagation();
    closeAndFocusTrigger();
  }

  function handleFocusOut(event: FocusEvent) {
    if (open && !wrapper.contains(event.relatedTarget as Node | null)) {
      open = false;
    }
  }
</script>

<div class="actions" bind:this={wrapper} on:focusout={handleFocusOut}>
  <button
    class="trigger"
    type="button"
    aria-label={label}
    aria-expanded={open}
    title={label}
    {disabled}
    bind:this={trigger}
    on:click={toggle}
    on:keydown={handleKeydown}
  >
    <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
      <circle cx="3" cy="8" r="1.15" />
      <circle cx="8" cy="8" r="1.15" />
      <circle cx="13" cy="8" r="1.15" />
    </svg>
  </button>

  {#if open && !disabled}
    <div class="options" class:up={opensUp} bind:this={panel}>
      {#each actions as action (action.label)}
        <button
          type="button"
          class:destructive={action.destructive}
          on:keydown={handleKeydown}
          on:click={() => {
            closeAndFocusTrigger();
            action.run();
          }}
        >
          {action.label}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .actions {
    position: relative;
  }

  .trigger {
    display: grid;
    width: 1.75rem;
    height: 1.75rem;
    place-items: center;
    padding: 0;
    border-radius: 0.4rem;
    color: var(--history-muted);
  }

  .trigger:hover:not(:disabled),
  .trigger[aria-expanded="true"] {
    color: var(--ink);
    background: var(--hover);
  }

  .trigger:disabled {
    opacity: 0.45;
  }

  .options {
    position: absolute;
    z-index: 2;
    inset-block-start: calc(100% + 0.25rem);
    inset-inline-end: 0;
    display: grid;
    min-width: 9rem;
    padding: 0.25rem;
    border: 1px solid var(--line);
    border-radius: 0.55rem;
    background: var(--elevated);
    box-shadow: var(--menu-shadow);
  }

  .options.up {
    inset-block: auto calc(100% + 0.25rem);
  }

  .options button {
    border-radius: 0.3rem;
    padding: 0.45rem 0.6rem;
    text-align: start;
    font-size: 0.875rem;
    white-space: nowrap;
  }

  .options button:hover {
    background: var(--hover);
  }

  .options button:focus-visible {
    outline-offset: -2px;
  }

  .destructive {
    color: var(--danger);
  }
</style>
