<script lang="ts">
  import type { AppSection } from "$lib/types/app-shell";

  export let currentSection: AppSection;
  export let onSelectSection: (section: AppSection) => void;

  const destinations = [
    { id: "recording", label: "Recorder" },
    { id: "history", label: "History" },
    { id: "settings", label: "Settings" }
  ] as const;

  $: activeDestination = currentSection === "diagnostics" ? "settings" : currentSection;
</script>

<aside class="sidebar">
  <nav aria-label="Workspace">
    {#each destinations as destination}
      <button
        class:active={activeDestination === destination.id}
        type="button"
        aria-current={activeDestination === destination.id ? "page" : undefined}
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
        <span>{destination.label}</span>
      </button>
    {/each}
  </nav>
</aside>

<style>
  .sidebar {
    min-width: 0;
    padding: 1.4rem 0.85rem;
    background: #17191f;
    border-right: 1px solid var(--line);
  }

  nav {
    display: grid;
    gap: 0.375rem;
  }

  button {
    width: 100%;
    text-align: start;
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-height: 2.65rem;
    padding: 0.45rem 0.75rem;
    border: 1px solid transparent;
    border-radius: 0.6rem;
    font-size: 0.875rem;
    font-weight: 550;
    color: var(--muted);
  }

  svg {
    flex: none;
  }

  button:hover {
    background: rgba(255, 255, 255, 0.05);
    color: var(--ink);
  }

  button.active {
    color: var(--accent);
    border-color: #32364b;
    background: #242738;
  }

  @media (max-width: 650px) {
    .sidebar {
      padding: 0.55rem 0.65rem;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }

    nav {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    button {
      justify-content: center;
      gap: 0.4rem;
      padding-inline: 0.3rem;
    }
  }
</style>
