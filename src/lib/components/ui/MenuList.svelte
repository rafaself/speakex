<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fade } from "svelte/transition";

  export let label: string;
  export let triggerId: string | undefined = undefined;
  export let value: string;
  export let options: Array<{ value: string; label: string; disabled?: boolean }> = [];
  export let disabled = false;
  export let compact = false;
  export let onSelect: (value: string) => void;

  const menuGap = 8;
  let isOpen = false;
  let opensUpward = false;
  let rootElement: HTMLDivElement | null = null;
  let triggerElement: HTMLButtonElement | null = null;
  let panelElement: HTMLDivElement | null = null;
  let optionElements: Array<HTMLButtonElement | null> = [];
  let highlightedIndex = -1;
  let selectedIndex = -1;
  let selectedOption: { value: string; label: string; disabled?: boolean } | null = null;
  let typeahead = "";
  let lastTypedAt = 0;

  $: selectedIndex = options.findIndex((option) => option.value === value);
  $: selectedOption = selectedIndex >= 0 ? options[selectedIndex] : null;
  $: listboxId = `${triggerId ?? label.toLowerCase().replace(/\s+/g, "-")}-menu-listbox`;
  $: if (isOpen && (disabled || options.length === 0)) closeMenu(false);
  $: if (isOpen && options.length) void tick().then(placeMenu);

  onMount(() => {
    const handlePointerDown = (event: PointerEvent) => {
      if (!isOpen || !(event.target instanceof Node)) {
        return;
      }

      if (!rootElement?.contains(event.target)) {
        closeMenu(false);
      }
    };
    const handleScroll = (event: Event) => {
      if (event.target instanceof Node && panelElement?.contains(event.target)) return;
      placeMenu();
    };

    document.addEventListener("pointerdown", handlePointerDown);
    window.addEventListener("resize", placeMenu);
    window.addEventListener("scroll", handleScroll, true);

    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      window.removeEventListener("resize", placeMenu);
      window.removeEventListener("scroll", handleScroll, true);
    };
  });

  function placeMenu() {
    if (!isOpen || !triggerElement || !panelElement) return;

    const trigger = triggerElement.getBoundingClientRect();
    let top = 0;
    let bottom = window.innerHeight;
    for (let ancestor = rootElement?.parentElement; ancestor; ancestor = ancestor.parentElement) {
      if (/^(auto|scroll|hidden|clip|overlay)$/u.test(getComputedStyle(ancestor).overflowY)) {
        const scrollTop = ancestor.getBoundingClientRect().top + ancestor.clientTop;
        top = Math.max(top, scrollTop);
        bottom = Math.min(bottom, scrollTop + ancestor.clientHeight);
      }
    }

    // Measure at the normal height cap before applying the scroll container's limit.
    panelElement.style.removeProperty("max-height");
    const preferredHeight = panelElement.getBoundingClientRect().height;
    const above = trigger.top - top - menuGap;
    const below = bottom - trigger.bottom - menuGap;
    opensUpward = below < preferredHeight && above > below;
    const availableHeight = opensUpward ? above : below;
    if (availableHeight < preferredHeight) {
      panelElement.style.maxHeight = `${Math.max(0, Math.floor(availableHeight))}px`;
    }
  }

  function fadeMenu(panel: Element) {
    const reducedMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    return fade(panel, { duration: reducedMotion ? 0 : 140 });
  }

  function getNextEnabledIndex(startIndex: number, direction: 1 | -1): number {
    if (options.length === 0) {
      return -1;
    }

    let index = startIndex;

    for (let step = 0; step < options.length; step += 1) {
      index = (index + direction + options.length) % options.length;

      if (!options[index]?.disabled) {
        return index;
      }
    }

    return -1;
  }

  function getFirstEnabledIndex(): number {
    return options.findIndex((option) => !option.disabled);
  }

  async function openMenu(preferredIndex = selectedIndex >= 0 ? selectedIndex : getFirstEnabledIndex()) {
    if (disabled || isOpen || options.length === 0) {
      return;
    }

    highlightedIndex = preferredIndex >= 0 && !options[preferredIndex]?.disabled ? preferredIndex : getFirstEnabledIndex();
    isOpen = true;
    await tick();
    placeMenu();
    await tick();
    if (isOpen) optionElements[highlightedIndex]?.focus();
  }

  function closeMenu(restoreFocus = true) {
    isOpen = false;
    highlightedIndex = -1;
    typeahead = "";

    if (restoreFocus) {
      triggerElement?.focus();
    }
  }

  function toggleMenu() {
    if (isOpen) {
      closeMenu();
      return;
    }

    void openMenu();
  }

  function selectOption(nextValue: string) {
    if (nextValue !== value) onSelect(nextValue);
    closeMenu();
  }

  function handleTriggerKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      void openMenu(selectedIndex >= 0 ? selectedIndex : getFirstEnabledIndex());
      return;
    }

    if (event.key === "ArrowUp") {
      event.preventDefault();
      void openMenu(selectedIndex >= 0 ? selectedIndex : getFirstEnabledIndex());
      return;
    }

    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void openMenu();
    }
  }

  function focusMatchingOption(event: KeyboardEvent, index: number) {
    const key = event.key.toLocaleLowerCase();
    const previous = event.timeStamp - lastTypedAt < 500 ? typeahead : "";
    typeahead = previous === key ? key : previous + key;
    lastTypedAt = event.timeStamp;

    const start = typeahead === key ? index + 1 : index;
    for (let offset = 0; offset < options.length; offset += 1) {
      const matchIndex = (start + offset) % options.length;
      const option = options[matchIndex];
      if (!option.disabled && option.label.toLocaleLowerCase().startsWith(typeahead)) {
        optionElements[matchIndex]?.focus();
        break;
      }
    }
  }

  function handleOptionKeydown(event: KeyboardEvent, index: number) {
    if (event.key.length === 1 && event.key !== " " && !event.isComposing &&
        !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      focusMatchingOption(event, index);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      const nextIndex = getNextEnabledIndex(index, 1);
      highlightedIndex = nextIndex;
      optionElements[nextIndex]?.focus();
      return;
    }

    if (event.key === "ArrowUp") {
      event.preventDefault();
      const nextIndex = getNextEnabledIndex(index, -1);
      highlightedIndex = nextIndex;
      optionElements[nextIndex]?.focus();
      return;
    }

    if (event.key === "Home") {
      event.preventDefault();
      const nextIndex = getFirstEnabledIndex();
      highlightedIndex = nextIndex;
      optionElements[nextIndex]?.focus();
      return;
    }

    if (event.key === "End") {
      event.preventDefault();

      for (let nextIndex = options.length - 1; nextIndex >= 0; nextIndex -= 1) {
        if (!options[nextIndex]?.disabled) {
          highlightedIndex = nextIndex;
          optionElements[nextIndex]?.focus();
          break;
        }
      }

      return;
    }

    if (event.key === "Escape") {
      event.preventDefault();
      closeMenu();
      return;
    }

    if (event.key === "Tab") {
      closeMenu();
    }
  }
</script>

<div class="menu-list" class:compact>
  <div class="menu-root" bind:this={rootElement} style:--menu-gap={`${menuGap}px`}>
    <button
      bind:this={triggerElement}
      id={triggerId}
      class="menu-trigger"
      type="button"
      aria-label={label}
      aria-describedby={selectedOption ? `${listboxId}-value` : undefined}
      aria-haspopup="listbox"
      aria-expanded={isOpen}
      aria-controls={isOpen ? listboxId : undefined}
      disabled={disabled || options.length === 0}
      on:click={toggleMenu}
      on:keydown={handleTriggerKeydown}
    >
      <span id={`${listboxId}-value`} class="menu-trigger-label">{selectedOption?.label ?? label}</span>
      <svg class:is-open={isOpen} width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <path d="m6 9 6 6 6-6" />
      </svg>
    </button>

    {#if isOpen}
      <div
        bind:this={panelElement}
        id={listboxId}
        class="menu-panel"
        class:opens-upward={opensUpward}
        role="listbox"
        aria-label={label}
        transition:fadeMenu
      >
        {#each options as option, index}
          <button
            bind:this={optionElements[index]}
            class:selected={value === option.value}
            class:highlighted={highlightedIndex === index}
            class="menu-option"
            type="button"
            role="option"
            tabindex="-1"
            aria-selected={value === option.value}
            disabled={option.disabled}
            on:click={() => selectOption(option.value)}
            on:focus={() => (highlightedIndex = index)}
            on:keydown={(event) => handleOptionKeydown(event, index)}
          >
            <span>{option.label}</span>
            {#if value === option.value}
              <svg class="menu-option-check" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true">
                <path d="M20 6 9 17l-5-5" />
              </svg>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .menu-list {
    width: 100%;
    min-width: 0;
  }

  .menu-root {
    position: relative;
    width: 100%;
  }

  .menu-trigger {
    width: 100%;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    background: var(--canvas);
    border: 1px solid var(--field-border);
    color: var(--ink);
    border-radius: 12px;
    padding: 0.75rem 0.9rem;
    text-align: left;
  }

  .menu-trigger:not(:disabled):where(:hover) {
    background: var(--surface);
  }

  .menu-trigger[aria-expanded="true"] {
    background: var(--selected);
  }

  .menu-trigger:focus-visible {
    outline: none;
    box-shadow: inset 0 0 0 1px var(--focus);
  }

  .menu-trigger:disabled {
    opacity: 0.5;
  }

  .menu-trigger svg {
    color: var(--muted);
    flex-shrink: 0;
    transition: transform 0.2s ease;
  }

  .menu-trigger svg.is-open {
    transform: rotate(180deg);
  }

  .menu-trigger-label {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .menu-panel {
    position: absolute;
    top: calc(100% + var(--menu-gap));
    left: 0;
    right: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    box-sizing: border-box;
    max-height: min(17rem, 45vh);
    overflow-y: auto;
    padding: 0.35rem;
    background: var(--elevated);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: var(--menu-shadow);
  }

  .menu-panel.opens-upward {
    top: auto;
    bottom: calc(100% + var(--menu-gap));
  }

  .menu-option {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.7rem 0.75rem;
    border-radius: 8px;
    text-align: left;
    overflow-wrap: anywhere;
    color: var(--ink);
  }

  .menu-option.highlighted,
  .menu-option:hover:not(:disabled),
  .menu-option:focus-visible {
    background: var(--hover);
    outline: none;
  }

  .menu-option.selected {
    color: var(--ink);
  }

  .menu-option:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .menu-option-check {
    color: var(--ink);
    flex-shrink: 0;
  }

  .compact .menu-trigger {
    gap: 0.45rem;
    min-height: 2.35rem;
    padding: 0.35rem 0.55rem;
    border-radius: 0.55rem;
    font-size: 0.875rem;
  }

  .compact .menu-trigger svg { width: 1rem; height: 1rem; }

  .compact .menu-trigger-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .compact .menu-panel { gap: 0.1rem; padding: 0.25rem; }
  .compact .menu-option { padding: 0.45rem 0.55rem; font-size: 0.875rem; }

  @media (prefers-reduced-motion: reduce) {
    .menu-trigger svg { transition: none; }
  }

  @media (forced-colors: active) {
    .menu-trigger:focus-visible, .menu-option:focus-visible {
      outline: 1px solid Highlight;
      outline-offset: -2px;
    }
  }
</style>
