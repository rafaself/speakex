<script lang="ts">
  import type { ModelDownloadProgress } from "$lib/native/settings";

  export let download: ModelDownloadProgress;

  $: percent = download.totalBytes > 0
    ? Math.min(100, Math.floor(100 * download.downloadedBytes / download.totalBytes))
    : null;
</script>

<div class="download">
  <progress aria-label="Whisper model download" value={percent ?? undefined} max="100"></progress>
  <div>
    <span role="status">{percent === 100 ? "Verifying model…" : "Downloading model…"}</span>
    {#if percent !== null && percent < 100}<span aria-hidden="true"> {percent}%</span>{/if}
  </div>
</div>

<style>
  .download { display: grid; gap: 0.45rem; color: var(--muted); font-size: 0.8125rem; }

  progress {
    appearance: none;
    width: 100%;
    height: 0.375rem;
    overflow: hidden;
    border: 0;
    border-radius: 999px;
    background: var(--selected);
    color: var(--ink);
    accent-color: var(--ink);
  }

  progress::-webkit-progress-bar { background: var(--selected); border-radius: 999px; }
  progress::-webkit-progress-value {
    background: var(--ink);
    border-radius: 999px;
    transition: width 180ms cubic-bezier(0.2, 0, 0, 1);
  }
  progress::-moz-progress-bar { background: var(--ink); border-radius: 999px; }

  @media (prefers-reduced-motion: reduce) {
    progress::-webkit-progress-value { transition: none; }
  }
</style>
