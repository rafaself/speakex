<script lang="ts">
  export let id: string | undefined = undefined;
  export let label: string;
  export let descriptionId: string | undefined = undefined;
  export let checked: boolean;
  export let disabled = false;
  export let onChange: (checked: boolean) => void;
</script>

<button
  {id}
  type="button"
  role="switch"
  aria-label={label}
  aria-describedby={descriptionId}
  aria-checked={checked}
  {disabled}
  on:click={() => onChange(!checked)}
>
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
</button>

<style>
  button {
    display: grid;
    place-items: center end;
    width: 2.375rem;
    height: var(--control-height);
    padding: 0;
    border-radius: var(--control-radius);
  }

  button:disabled {
    opacity: 0.55;
  }

  .track {
    position: relative;
    width: 2.25rem;
    height: 1.25rem;
    box-sizing: border-box;
    border: 1px solid var(--switch-border);
    border-radius: 999px;
    background: var(--switch-off);
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .thumb {
    position: absolute;
    inset-block-start: 1px;
    inset-inline-start: 1px;
    width: 1rem;
    height: 1rem;
    border-radius: 50%;
    background: var(--switch-thumb);
    transition: inset-inline-start 140ms ease;
  }

  button[aria-checked="true"] .track {
    border-color: var(--switch-on);
    background: var(--switch-on);
  }

  button[aria-checked="true"] .thumb {
    inset-inline-start: calc(100% - 1rem - 1px);
  }

  @media (prefers-reduced-motion: reduce) {
    .track, .thumb {
      transition: none;
    }
  }

  @media (forced-colors: active) {
    .track {
      forced-color-adjust: none;
      border-color: ButtonText;
      background: Canvas;
    }

    .thumb {
      forced-color-adjust: none;
      background: ButtonText;
    }

    button[aria-checked="true"] .track {
      border-color: Highlight;
      background: Highlight;
    }

    button[aria-checked="true"] .thumb {
      background: HighlightText;
    }
  }
</style>
