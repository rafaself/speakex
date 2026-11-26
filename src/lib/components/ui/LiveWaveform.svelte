<script lang="ts">
  import type { RecordingStatus } from "$lib/native/recording";

  export let snapshot: RecordingStatus | null = null;
  export let sessionId: string;

  const barCount = 36;
  const emptyLevels = () => new Array<number>(barCount).fill(0.08);
  let levels = emptyLevels();
  let displayedSessionId = "";

  $: if (sessionId !== displayedSessionId) {
    displayedSessionId = sessionId;
    levels = emptyLevels();
  }

  $: if (snapshot?.activeSessionId === sessionId) {
    const magnitude = Math.min((snapshot.inputPeak ?? 0) / 32768, 1);
    levels = [...levels.slice(1), Math.max(0.08, Math.sqrt(magnitude))];
  }
</script>

<div class="waveform" aria-hidden="true">
  {#each levels as level}
    <span style:scale={"1 " + level}></span>
  {/each}
</div>

<style>
  .waveform {
    display: grid;
    grid-template-columns: repeat(36, minmax(0, 1fr));
    justify-items: center;
    align-items: center;
    gap: clamp(3px, 0.9vw, 8px);
    height: 100%;
    width: 100%;
  }

  span {
    width: 100%;
    max-width: 5px;
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
    opacity: 0.84;
    transition: scale 130ms ease-out;
  }

  @media (prefers-reduced-motion: reduce) {
    span {
      transition: none;
    }
  }
</style>
