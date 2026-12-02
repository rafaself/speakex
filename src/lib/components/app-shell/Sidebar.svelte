<script lang="ts">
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
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor"
          stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          {#if destination.id === "recording"}
            <rect x="9" y="2" width="6" height="12" rx="3" />
            <path d="M5 10v1a7 7 0 0 0 14 0v-1M12 18v4M9 22h6" />
          {:else if destination.id === "history"}
            <path d="M4 7V3h4M4.6 7.4a8.5 8.5 0 1 1-1 7.6M12 8v4l2.5 2" />
          {:else}
            <circle cx="12" cy="12" r="3" />
            <path d="M10.3 3h3.4l.8 2.3 1.4.8 2.4-.5 1.7 2.9-1.6 1.8v1.7l1.6 1.8-1.7 2.9-2.4-.5-1.4.8-.8 2.3h-3.4l-.8-2.3-1.4-.8-2.4.5L4 13.8 5.6 12v-1.7L4 8.5l1.7-2.9 2.4.5 1.4-.8Z" transform="translate(0 1)" />
          {/if}
        </svg>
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
    border: 1px solid transparent;
    border-radius: 0.7rem;
    color: var(--muted);
  }

  button:last-child {
    margin-top: auto;
  }

  button:hover:not(.active) {
    background: var(--navigation-hover);
  }

  button.active {
    color: var(--accent);
    border-color: var(--field-border);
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
