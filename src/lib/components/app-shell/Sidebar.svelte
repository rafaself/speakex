<script lang="ts">
  import NavigationIcon from "$lib/components/ui/NavigationIcon.svelte";
  import type { AppSection } from "$lib/types/app-shell";

  export let currentSection: AppSection;
  export let onSelectSection: (section: AppSection) => void;

  const destinations = [
    { id: "recording", label: "Recorder" },
    { id: "history", label: "History" },
    { id: "settings", label: "Settings" }
  ] as const;
</script>

<aside class="sidebar">
  <nav aria-label="Workspace">
    {#each destinations as destination}
      <button
        class:active={currentSection === destination.id}
        type="button"
        aria-label={destination.label}
        aria-current={currentSection === destination.id ? "page" : undefined}
        on:click={() => onSelectSection(destination.id)}
      >
        <NavigationIcon name={destination.id} selected={currentSection === destination.id} size={18} />
        <span class="tooltip" aria-hidden="true">{destination.label}</span>
      </button>
    {/each}
  </nav>
</aside>

<style>
  .sidebar {
    min-width: 0;
    min-height: 0;
    padding: 0.8rem 0.55rem;
    background: var(--chrome);
    border-right: 1px solid var(--line);
    z-index: 1;
  }

  nav {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.45rem;
  }

  button {
    position: relative;
    display: grid;
    place-items: center;
    width: 2.5rem;
    height: 2.5rem;
    padding: 0;
    flex: none;
    border-radius: 0.7rem;
    color: var(--muted);
  }

  button:last-child {
    margin-top: auto;
  }

  button:hover:not(.active) {
    background: var(--navigation-hover);
    color: var(--ink);
  }

  button.active {
    color: var(--ink);
    background: var(--selected);
  }

  .tooltip {
    position: absolute;
    inset-inline-start: calc(100% + 0.65rem);
    border: 1px solid var(--line);
    border-radius: 0.45rem;
    padding: 0.35rem 0.55rem;
    background: var(--elevated);
    color: var(--ink);
    font-size: 0.78rem;
    white-space: nowrap;
    visibility: hidden;
    pointer-events: none;
  }

  button:hover .tooltip,
  button:focus-visible .tooltip {
    visibility: visible;
  }

  @media (max-width: 650px) {
    .sidebar {
      padding: 0.4rem 0.65rem;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }

    nav {
      flex-direction: row;
    }

    button:last-child {
      margin-top: 0;
      margin-inline-start: auto;
    }

    .tooltip {
      inset-inline: auto 0;
      top: calc(100% + 0.4rem);
    }
  }
</style>
