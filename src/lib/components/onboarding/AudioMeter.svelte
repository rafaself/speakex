<script lang="ts">
  export let active: boolean;
  export let peak: number | null;

  const weights = [0.25, 0.45, 0.62, 0.82, 1, 0.82, 0.62, 0.45, 0.25];
  let level = 0;
  let decay = false;

  $: update(active ? peak ?? 0 : 0);

  function update(next: number) {
    const normalized = next < 0.015 ? 0 : Math.sqrt(Math.min(1, next));
    decay = normalized < level;
    level = normalized;
  }
</script>

<div class="meter" class:active class:decay aria-hidden="true">
  {#each weights as weight, index (index)}
    <span style:--level={0.13 + level * weight * 0.87}></span>
  {/each}
</div>

<style>
  .meter {
    min-height: 3.4rem;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    color: var(--muted);
    opacity: 0.6;
    transition: opacity var(--ob-fast), color var(--ob-fast);
  }
  .meter.active { color: var(--ink); opacity: 1; }
  .meter span {
    width: 0.22rem;
    height: 2.65rem;
    border-radius: 999px;
    background: currentColor;
    transform: scaleY(var(--level));
    transition: transform 80ms cubic-bezier(0.2, 0, 0, 1);
  }
  .meter.decay span { transition-duration: 240ms; }
  @media (max-height: 655px) {
    .meter { min-height: 2.8rem; }
    .meter span { height: 2.3rem; }
  }
  @media (prefers-reduced-motion: reduce) {
    .meter, .meter span { transition: none; }
  }
</style>
