<script lang="ts">
  export let label: string;
  export let description = "";
  export let controlId: string | undefined = undefined;
  export let stacked = false;
  export let divider = true;
</script>

<div class="row" class:stacked class:divider>
  <div class="row-content">
    <div class="copy">
      {#if controlId}
        <label class="label" for={controlId}>{label}</label>
      {:else}
        <div class="label">{label}</div>
      {/if}
      {#if description}
        <p id={controlId ? `${controlId}-description` : undefined}>{description}</p>
      {/if}
    </div>
    <div class="control"><slot /></div>
  </div>
  <slot name="help" />
</div>

<style>
  .row {
    min-width: 0;
    padding: 0.9rem 0;
    overflow-wrap: anywhere;
  }

  .row-content {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.65rem 1.25rem;
  }

  .divider {
    border-block-start: 1px solid var(--line);
  }

  .copy {
    flex: 1 1 0;
    min-width: 0;
  }

  .label {
    display: block;
    font-size: 0.94rem;
    font-weight: 500;
    line-height: 1.4;
  }

  p {
    margin: 0.3rem 0 0;
    color: var(--muted);
    font-size: 0.875rem;
    line-height: 1.45;
  }

  .control {
    min-width: 0;
    max-width: 54%;
    text-align: end;
  }

  .control:empty {
    display: none;
  }

  .stacked .row-content {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: start;
  }

  .stacked .control {
    max-width: none;
    text-align: start;
  }

  @container settings-detail (min-width: 35rem) {
    .stacked .row-content {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
    }
  }
</style>
