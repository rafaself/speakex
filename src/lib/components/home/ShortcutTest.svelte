<script lang="ts">
  import { onDestroy } from "svelte";
  import { cancelRecordingShortcutTest, testRecordingShortcut } from "$lib/native/shortcut";

  export let enabled = false;
  export let triggerId: string | undefined = undefined;
  export let waiting = false;

  let message = "";
  let stopping = false;
  let armed = false;
  let disposed = false;

  async function startTest() {
    waiting = true;
    message = "Switch to another app and press your recording shortcut within 20 seconds.";

    try {
      await testRecordingShortcut((result) => {
        if (disposed) return;
        waiting = false;
        armed = false;
        message = result === "received"
          ? "Shortcut received from another app."
          : result === "timedOut"
            ? "SpeakeX didn’t receive the shortcut. Try the test again or start from the Recorder or tray."
            : "Shortcut test cancelled.";
      });
      if (disposed && waiting) {
        await cancelRecordingShortcutTest();
      } else {
        armed = waiting;
      }
    } catch (error) {
      message = typeof error === "string" ? error : "SpeakeX couldn’t test the shortcut. Try again.";
      waiting = false;
    }
  }

  async function cancelTest() {
    stopping = true;
    try {
      await cancelRecordingShortcutTest();
    } catch {
      message = "The shortcut test will end when its timer runs out.";
    } finally {
      stopping = false;
    }
  }

  onDestroy(() => {
    disposed = true;
    if (waiting && armed) void cancelRecordingShortcutTest().catch(() => {});
  });
</script>

<div class="shortcut-test">
  {#if waiting}
    <button type="button" disabled={!armed || stopping} on:click={cancelTest}>Cancel test</button>
  {:else if enabled}
    <button id={triggerId} type="button" on:click={startTest}>Test shortcut</button>
  {/if}
  <p aria-live="polite">{message}</p>
</div>

<style>
  .shortcut-test {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.65rem;
  }

  button {
    border: 1px solid var(--line);
    border-radius: 0.6rem;
    padding: 0.45rem 0.8rem;
    color: var(--ink);
    font-size: 0.85rem;
  }

  button:hover { background: var(--surface); }
  button:disabled { opacity: 0.55; }
  p { margin: 0; color: var(--muted); font-size: 0.85rem; }
</style>
