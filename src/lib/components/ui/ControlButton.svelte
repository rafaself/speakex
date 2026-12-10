<script lang="ts">
  export let id: string | undefined = undefined;
  export let label: string | undefined = undefined;
  export let variant: "quiet" | "primary" = "quiet";
  export let disabled = false;
</script>

<button {id} type="button" aria-label={label} class:primary={variant === "primary"} {disabled} on:click>
  <slot />
</button>

<style>
  button {
    box-sizing: border-box;
    min-height: var(--control-height);
    max-width: 100%;
    padding: 0.25rem 0.7rem;
    border: 1px solid var(--control-border);
    border-radius: var(--control-radius);
    background: var(--control-surface);
    font-size: 0.875rem;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }

  button:hover:not(:disabled) {
    background: var(--control-hover);
  }

  button.primary {
    border-color: transparent;
    background: var(--ink);
    color: var(--canvas);
    font-weight: 600;
  }

  button.primary:hover:not(:disabled) {
    background: var(--muted);
  }

  button:disabled {
    opacity: 0.45;
  }
</style>
