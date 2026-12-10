<script lang="ts">
  import { onDestroy } from "svelte";
  import ControlButton from "$lib/components/ui/ControlButton.svelte";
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
    <ControlButton disabled={!armed || stopping} on:click={cancelTest}>Cancel test</ControlButton>
  {:else if enabled}
    <ControlButton id={triggerId} on:click={startTest}>Test shortcut</ControlButton>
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

  p { margin: 0; color: var(--muted); font-size: 0.85rem; }
</style>
