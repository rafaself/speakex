<script lang="ts">
  export let title: string;
</script>

<section class="setting-group">
  <h3>{title}</h3>
  <slot />
</section>

<style>
  :global(.setting-group) + section {
    margin-block-start: 2rem;
  }

  h3 {
    margin: 0 0 0.8rem;
    color: var(--ink);
    font-size: 0.94rem;
    font-weight: 600;
    line-height: 1.4;
  }
</style>
