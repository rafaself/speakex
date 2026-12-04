<script lang="ts">
  import { onMount, tick } from "svelte";
  import { get } from "svelte/store";
  import ShortcutTest from "$lib/components/home/ShortcutTest.svelte";
  import type { SettingsWorkspace } from "$lib/features/settings/workspace";
  import {
    buildModifierTokens, captureShortcutFromKeyboardEvent, getRecordingShortcutDisplayTokens
  } from "$lib/features/shortcut/presenter";
  import { setRecordingShortcutCaptureActive } from "$lib/native/shortcut";

  export let settings: SettingsWorkspace;
  export let canTest: boolean;
  export let onBusyChange: (busy: boolean) => void;

  const { view, actions } = settings;
  let captureButton: HTMLButtonElement;
  let captureArea: HTMLDivElement;
  let captureOpen = false;
  let arming = false;
  let isTesting = false;
  let saving = false;
  let disposed = false;
  let pendingNativeCapture = Promise.resolve();
  let draft: string | null = null;
  let originalDraft: string | null = null;
  let preview: string | null = null;
  let pressed: string[] = [];
  let feedback = "";
  let savedShortcut: string | null = null;

  $: ({ props, activeRecordingShortcut, recordingShortcutStatus, recordingShortcutError, defaultRecordingShortcut } = $view);
  $: configured = activeRecordingShortcut ?? props.settingsDraft.shortcut ??
    recordingShortcutStatus?.requestedShortcut ?? defaultRecordingShortcut;
  $: canRestoreDefault = getRecordingShortcutDisplayTokens(draft ?? configured).join("+") !==
    getRecordingShortcutDisplayTokens(defaultRecordingShortcut).join("+");
  $: tokens = pressed.length ? pressed : getRecordingShortcutDisplayTokens(
    captureOpen ? preview ?? draft ?? configured : draft ?? configured
  );
  $: busy = saving || props.isRecordingShortcutBusy || isTesting;
  $: onBusyChange(busy || captureOpen || arming || props.autoPastePermission === "requesting");

  function guardNativeCapture(active: boolean) {
    const next = pendingNativeCapture.then(() => setRecordingShortcutCaptureActive(active));
    pendingNativeCapture = next.catch(() => undefined);
    return next;
  }

  async function openCapture() {
    if (busy || captureOpen || arming) return;
    originalDraft = draft;
    preview = draft;
    feedback = "";
    captureOpen = true;
    arming = true;
    try {
      await guardNativeCapture(true);
    } catch {
      if (!disposed && captureOpen) {
        finishCapture(false);
        feedback = "SpeakeX couldn’t start shortcut capture. Try again.";
      }
    } finally {
      arming = false;
      if (captureOpen && !disposed) {
        await tick();
        captureButton?.focus();
      }
    }
  }

  function finishCapture(accept: boolean, focus = false) {
    if (!captureOpen) return;

    draft = accept ? preview : originalDraft;
    captureOpen = false;
    pressed = [];
    feedback = "";
    void guardNativeCapture(false).catch(() => undefined);
    if (focus) captureButton?.focus();
  }

  function captureKey(event: KeyboardEvent) {
    if (!captureOpen) return;
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey) return;
    event.preventDefault();
    event.stopPropagation();
    if (arming || event.repeat || event.isComposing) return;

    const plainKey = !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    if (event.key === "Escape" && plainKey) {
      finishCapture(false, true);
      return;
    }
    if (event.key === "Enter" && plainKey && preview) {
      finishCapture(true, true);
      return;
    }

    const result = captureShortcutFromKeyboardEvent(event);
    if (result.kind === "shortcut") {
      preview = result.value;
      pressed = getRecordingShortcutDisplayTokens(preview);
      feedback = "";
    } else if (result.kind === "invalid" || result.kind === "incomplete") {
      pressed = getRecordingShortcutDisplayTokens(buildModifierTokens(event).join("+"));
      feedback = result.message;
    }
  }

  function showHeldModifiers(event: KeyboardEvent) {
    if (!captureOpen) return;
    pressed = getRecordingShortcutDisplayTokens(buildModifierTokens(event).join("+"));
  }

  function handleFocusOut(event: FocusEvent) {
    if (arming) return;
    if (!(event.relatedTarget instanceof Node) || !captureArea.contains(event.relatedTarget)) finishCapture(false);
  }

  async function applyShortcut() {
    if (captureOpen || busy) return;
    saving = true;
    savedShortcut = null;
    try {
      if (await actions.onApplyCapturedRecordingShortcut(draft ?? configured)) {
        savedShortcut = get(view).activeRecordingShortcut;
        draft = null;
      }
    } finally {
      saving = false;
    }
  }

  onMount(() => {
    const leaveWindow = () => finishCapture(false);
    window.addEventListener("blur", leaveWindow);
    return () => {
      disposed = true;
      if (captureOpen) void guardNativeCapture(false).catch(() => undefined);
      window.removeEventListener("blur", leaveWindow);
    };
  });
</script>

<div class="shortcut-config" bind:this={captureArea} onfocusout={handleFocusOut}>
  <button bind:this={captureButton} class="keys" class:listening={captureOpen} type="button"
    aria-label="Capture shortcut keys" aria-describedby="onboarding-shortcut-help"
    aria-pressed={captureOpen} disabled={busy}
    onclick={openCapture} onkeydown={captureKey} onkeyup={showHeldModifiers}>
    {#each tokens as token, index (index + ":" + token)}
      <kbd class:pressed={pressed.includes(token)}>{token}</kbd>
    {/each}
  </button>
  <p id="onboarding-shortcut-help" class="ob-note shortcut-status" aria-live="polite">
    {#if captureOpen}
      {arming ? "Preparing shortcut capture…" : feedback || "Press a combination. Enter accepts it and Esc cancels."}
    {:else if !saving && (recordingShortcutError || recordingShortcutStatus?.detail)}
      {props.recordingShortcutStatusMessage}
    {:else if savedShortcut && activeRecordingShortcut}
      Shortcut active. You can test it from another app.
    {:else if draft}
      Activate this combination to start or stop recording from any app.
    {:else if activeRecordingShortcut && !recordingShortcutStatus?.detail}
      Shortcut active. Press it again to stop recording.
    {:else}
      {props.usesDesktopShortcutSetup && recordingShortcutStatus?.state === "setupRequired"
        ? "Your desktop will ask you to confirm the system-wide shortcut."
        : props.recordingShortcutStatusMessage}
    {/if}
  </p>
  <div class="shortcut-actions">
    {#if captureOpen}
      <button type="button" class="ob-button quiet" onclick={() => finishCapture(false, true)}>Cancel</button>
      <button type="button" class="ob-button secondary" disabled={!preview || arming}
        onclick={() => finishCapture(true, true)}>Use combination</button>
    {:else}
      <button type="button" class="ob-button secondary" disabled={busy || arming}
        onclick={openCapture}>Change shortcut</button>
      {#if canRestoreDefault}
        <button type="button" class="ob-button quiet" disabled={busy}
          onclick={() => { draft = defaultRecordingShortcut; savedShortcut = null; }}>Use default</button>
      {/if}
      {#if draft || !activeRecordingShortcut}
        <button type="button" class="ob-button secondary" disabled={busy}
          onclick={applyShortcut}>{saving ? "Activating…" : props.usesDesktopShortcutSetup
            ? "Enable global shortcut" : "Activate shortcut"}</button>
      {/if}
    {/if}
  </div>
</div>

{#if activeRecordingShortcut && !captureOpen}
  <div class="shortcut-extras">
    <ShortcutTest enabled={canTest && !saving} bind:waiting={isTesting} />

    <label class="auto-paste">
      <span>
        <strong>Auto-paste</strong>
        <small>Paste your transcript into the active app after shortcut recordings.</small>
      </span>
      <input type="checkbox" checked={props.isAutoPasteEnabled}
        disabled={props.isAutoPasteBusy}
        onclick={(event) => {
          event.preventDefault();
          actions.onToggleAutoPaste();
        }} />
    </label>
    {#if props.settingsDraft.pasteAfterShortcutRecording && props.autoPastePermission && props.autoPastePermission !== "native"}
      <p class="ob-note" aria-live="polite">
        {props.autoPastePermission === "requesting" ? "Waiting for keyboard access…"
          : props.autoPastePermission === "ready" ? "Keyboard access is enabled."
          : "Auto-paste is off. Transcripts go to the clipboard until you allow keyboard access."}
      </p>
      {#if props.autoPastePermission === "needsPermission"}
        <div class="permission-actions">
          <button class="ob-button secondary" type="button" disabled={props.isAutoPasteBusy}
            onclick={actions.onRequestAutoPastePermission}>Allow keyboard access</button>
          <button class="ob-button quiet" type="button" disabled={props.isAutoPasteBusy}
            onclick={() => actions.onToggleSetting("pasteAfterShortcutRecording")}>Cancel auto-paste setup</button>
        </div>
      {/if}
    {/if}
  </div>
{/if}

{#if $view.settingsError}
  <p class="onboarding-error" role="alert">{$view.settingsError}</p>
{/if}

<style>
  .shortcut-config { display: grid; gap: 0.6rem; justify-items: center; text-align: center; }
  .keys {
    display: flex;
    justify-content: center;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
    min-height: 3.85rem;
    width: 100%;
    border: 1px solid transparent;
    border-radius: 0.6rem;
    transition: background-color var(--ob-fast), border-color var(--ob-fast);
  }
  .keys:hover, .keys.listening { background: var(--surface); }
  .keys.listening { border-color: var(--field-border); }
  kbd {
    display: grid;
    place-items: center;
    min-inline-size: 1.6rem;
    min-block-size: 2.2rem;
    padding-inline: 0.55rem;
    border: 1px solid var(--field-border);
    border-bottom-width: 2px;
    border-radius: 0.4rem;
    background: var(--surface);
    color: var(--ink);
    font: 600 0.85rem/1 ui-monospace, "SFMono-Regular", Consolas, monospace;
    transition: transform 105ms var(--ob-ease), background-color var(--ob-fast);
  }
  kbd.pressed { transform: translateY(2px); background: var(--selected); }
  .shortcut-status { min-height: 2lh; max-inline-size: 43ch; }
  .shortcut-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 0.4rem; min-height: 2.3rem; }
  .shortcut-extras { display: grid; align-items: start; gap: 0.65rem; border-top: 1px solid var(--line); padding-top: 0.65rem; }
  .auto-paste { display: flex; justify-content: space-between; align-items: center; gap: 0.75rem; cursor: pointer; }
  .auto-paste strong, .auto-paste small { display: block; }
  .auto-paste strong { font-size: 0.875rem; }
  .auto-paste small { color: var(--muted); font-size: 0.78rem; margin-top: 0.15rem; }
  .auto-paste input { inline-size: 1rem; block-size: 1rem; accent-color: var(--ink); flex: none; }
  .permission-actions { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  @media (prefers-reduced-motion: reduce) {
    .keys, kbd { transition: none; }
    kbd.pressed { transform: none; }
  }
</style>
