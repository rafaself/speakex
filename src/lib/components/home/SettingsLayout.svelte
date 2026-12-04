<script lang="ts">
  import { tick } from "svelte";
  import NavigationIcon from "$lib/components/ui/NavigationIcon.svelte";
  import {
    findSettings,
    settingsSections,
    type SettingsSearchResult,
    type SettingsSectionId
  } from "$lib/features/settings/navigation";

  export let section: SettingsSectionId;
  export let status: string;
  export let onSelectSection: (section: SettingsSectionId) => void;

  let query = "";
  let detail: HTMLElement;
  let heading: HTMLHeadingElement;

  $: selectedSection = settingsSections.find(({ id }) => id === section)!;
  $: results = findSettings(query);
  $: if (section && detail) detail.scrollTop = 0;

  async function openResult(result: SettingsSearchResult) {
    query = "";
    onSelectSection(result.section);
    await tick();

    const control = result.controlId
      ? detail?.querySelector<HTMLElement>(`#${result.controlId}:enabled`)
      : null;
    (control ?? heading)?.focus();
  }
</script>

<div class="settings-layout">
  <aside class="settings-sidebar" aria-label="Settings navigation">
    <h1>Settings</h1>

    <form role="search" on:submit|preventDefault={() => results[0] && openResult(results[0])}>
      <span class="search-icon" aria-hidden="true"></span>
      <input
        type="search"
        placeholder="Search settings"
        aria-label="Search settings"
        bind:value={query}
        on:keydown={(event) => {
          if (event.key === "Escape") query = "";
        }}
      />
    </form>

    {#if query.trim()}
      <div class="search-results" role="region" aria-label="Settings search results">
        {#if results.length}
          <ul>
            {#each results as result (result.controlId ?? result.section)}
              <li>
                <button type="button" on:click={() => openResult(result)}>
                  {result.label}
                  {#if result.controlId}
                    <span>{settingsSections.find(({ id }) => id === result.section)?.label}</span>
                  {/if}
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p role="status">No matching settings.</p>
        {/if}
      </div>
    {/if}

    <nav aria-label="Settings sections">
      {#each settingsSections as item (item.id)}
        <button
          class:active={section === item.id}
          type="button"
          aria-current={section === item.id ? "page" : undefined}
          on:click={() => {
            query = "";
            onSelectSection(item.id);
          }}
        >
          <NavigationIcon name={item.id} selected={section === item.id} />
          <span>{item.label}</span>
        </button>
      {/each}
    </nav>

    <p class="settings-status" role="status">{status}</p>
  </aside>

  <section class="detail" aria-labelledby="settings-detail-heading" bind:this={detail}>
    <div class="detail-content">
      <header>
        <h2 id="settings-detail-heading" tabindex="-1" bind:this={heading}>{selectedSection.label}</h2>
        <p>{selectedSection.description}</p>
      </header>
      <slot />
    </div>
  </section>
</div>

<style>
  .settings-layout {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 12.5rem) minmax(0, 1fr);
    min-height: 0;
    min-width: 0;
  }

  .settings-sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    padding: 1.35rem 0.75rem 0.85rem;
    overflow: auto;
    border-inline-end: 1px solid var(--line);
    background: var(--sidebar);
  }

  h1 {
    margin: 0 0.5rem 0.9rem;
    font-size: 1.2rem;
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  form {
    position: relative;
    margin: 0 0 0.9rem;
  }

  input {
    display: block;
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    border: 1px solid var(--field-border);
    border-radius: 0.55rem;
    background: var(--canvas);
    color: var(--ink);
    padding: 0.55rem 0.55rem 0.55rem 1.9rem;
    font: inherit;
    font-size: 0.83rem;
  }

  input::placeholder {
    color: var(--muted);
  }

  input:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .search-icon {
    position: absolute;
    top: 50%;
    inset-inline-start: 0.65rem;
    width: 0.55rem;
    height: 0.55rem;
    transform: translateY(-62%);
    border: 1px solid var(--muted);
    border-radius: 50%;
    pointer-events: none;
  }

  .search-icon::after {
    content: "";
    position: absolute;
    top: 100%;
    left: 85%;
    width: 0.3rem;
    border-top: 1px solid var(--muted);
    transform-origin: left;
    transform: rotate(45deg);
  }

  nav {
    display: grid;
    gap: 0.2rem;
  }

  button {
    width: 100%;
    min-height: 2.2rem;
    box-sizing: border-box;
    padding: 0.45rem 0.65rem;
    border-radius: 0.45rem;
    color: var(--muted);
    font-size: 0.87rem;
    line-height: 1.3;
    text-align: start;
    overflow-wrap: anywhere;
  }

  nav button {
    display: grid;
    grid-template-columns: 1rem minmax(0, 1fr);
    align-items: center;
    gap: 0.55rem;
  }

  button:hover {
    background: var(--navigation-hover);
    color: var(--ink);
  }

  button.active {
    background: var(--selected);
    color: var(--ink);
    font-weight: 600;
  }

  .search-results {
    flex: 0 1 auto;
    max-height: 11rem;
    overflow-y: auto;
    margin: 0 0 0.85rem;
    padding: 0.15rem 0.2rem 0.55rem;
    border-bottom: 1px solid var(--line);
  }

  .search-results ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .search-results button {
    color: var(--ink);
  }

  .search-results button span {
    display: block;
    margin-top: 0.15rem;
    color: var(--muted);
    font-size: 0.73rem;
  }

  .search-results p,
  .settings-status {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .search-results p {
    padding: 0.45rem;
  }

  .settings-status:not(:empty) {
    margin-top: auto;
    padding: 1rem 0.5rem 0;
  }

  .detail {
    min-width: 0;
    min-height: 0;
    overflow: auto;
    background: var(--canvas);
  }

  .detail-content {
    container: settings-detail / inline-size;
    width: 100%;
    max-width: 53rem;
    box-sizing: border-box;
    margin: 0 auto;
    padding: clamp(1.55rem, 4.3vw, 3.5rem) clamp(1.25rem, 3.6vw, 3rem) 2.5rem;
  }

  header {
    padding-bottom: 1.4rem;
    border-bottom: 1px solid var(--line);
    margin-bottom: 0.25rem;
  }

  h2 {
    margin: 0;
    color: var(--ink);
    font-size: clamp(1.65rem, 3vw, 2rem);
    font-weight: 620;
    letter-spacing: -0.034em;
    overflow-wrap: anywhere;
  }

  h2:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 0.3rem;
    border-radius: 0.2rem;
  }

  header p {
    margin: 0.45rem 0 0;
    color: var(--muted);
    font-size: 0.9rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  @media (max-width: 550px) {
    .settings-layout {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, auto) minmax(0, 1fr);
    }

    .settings-sidebar {
      max-height: 35vh;
      padding-top: 0.75rem;
      border-inline-end: 0;
      border-bottom: 1px solid var(--line);
    }

    nav {
      display: flex;
      flex-wrap: wrap;
    }

    nav button {
      width: auto;
    }
  }
</style>
