<script lang="ts">
  export let tokens: string[];
  export let pressed: string[] = [];
</script>

{#if tokens.length > 0}
  <span class="shortcut-keys">
    {#each tokens as token, index (index + ":" + token)}
      <span class="token">
        {#if index > 0}<span class="separator">+</span>{/if}
        <kbd class:pressed={pressed.includes(token)}>{token}</kbd>
      </span>
    {/each}
  </span>
{/if}

<style>
  .shortcut-keys {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 0.15rem;
    box-sizing: border-box;
    max-inline-size: 100%;
    padding: 0.2rem 0.45rem;
    border: 1px solid var(--control-border);
    border-radius: 999px;
    background: var(--control-surface);
    color: var(--ink);
    font-size: 0.78rem;
    font-weight: 500;
    line-height: 1.15;
    vertical-align: middle;
  }

  .token {
    display: inline-flex;
    align-items: baseline;
    gap: 0.15rem;
    min-inline-size: 0;
    max-inline-size: 100%;
  }

  .separator { color: var(--muted); }

  kbd {
    font: inherit;
    padding-inline: 0.1rem;
    border-radius: 0.2rem;
    overflow-wrap: anywhere;
  }

  kbd.pressed {
    background: var(--control-hover);
    box-shadow: 0 0 0 1px var(--control-border);
  }
</style>
