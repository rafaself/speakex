<script lang="ts">
  export let id: string;
  export let providerLabel: string;
  export let value: string;
  export let saved = false;
  export let disabled = false;
  export let onEdit: (value: string) => void;
</script>

<div class="key-field">
  <input
    {id}
    {value}
    {disabled}
    type="password"
    autocomplete="off"
    spellcheck="false"
    on:input={(event) => onEdit(event.currentTarget.value)}
    placeholder={saved ? "••••••••••••" : "Paste your API key"}
  />
  {#if saved}
    <span class="field-indicator" role="img" aria-label={providerLabel + " API key saved"}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3">
        <path d="M20 6 9 17l-5-5" />
      </svg>
    </span>
  {/if}
</div>

<style>
  .key-field {
    width: 100%;
    min-width: 0;
    min-height: 2.35rem;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.65rem;
    border: 1px solid var(--field-border);
    border-radius: var(--control-radius);
    background: var(--control-surface);
    color: var(--ink);
  }

  .key-field:focus-within {
    border-color: var(--focus);
    box-shadow: inset 0 0 0 1px var(--focus);
  }

  @media (forced-colors: active) {
    .key-field:focus-within {
      outline: 1px solid Highlight;
      outline-offset: -2px;
    }
  }

  input {
    flex: 1;
    min-width: 0;
    border: none;
    padding: 0.5rem 0;
    background: transparent;
    color: inherit;
    font: inherit;
    outline: none;
    appearance: none;
    -webkit-appearance: none;
  }

  input::placeholder { color: var(--muted); }

  input::-webkit-credentials-auto-fill-button,
  input::-webkit-caps-lock-indicator,
  input::-webkit-strong-password-auto-fill-button,
  input::-webkit-textfield-decoration-container,
  input::-ms-reveal,
  input::-ms-clear {
    display: none;
    visibility: hidden;
    pointer-events: none;
  }

  .field-indicator { display: flex; color: var(--success); flex-shrink: 0; }
</style>
