<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import ControlButton from "$lib/components/ui/ControlButton.svelte";
  import type { HistoryEntryViewModel } from "$lib/features/history/types";
  import { getHistoryAudio, type HistoryTranscription } from "$lib/native/history";
  import { copyTranscript } from "$lib/native/transcription";
  import HistoryActions from "./HistoryActions.svelte";

  export let historyState: "loading" | "ready" | "error" = "loading";
  export let historyError = "";
  export let historyEntries: HistoryEntryViewModel[] = [];
  export let historyDetailState: "idle" | "loading" | "ready" | "error" = "idle";
  export let historyDetailError = "";
  export let isClearingHistory = false;
  export let historyBusyEntryId: string | null = null;
  export let selectedHistoryEntryId: string | null = null;
  export let selectedHistoryEntry: HistoryTranscription | null = null;
  export let offerHistorySaving = false;
  export let settingsSavePending = false;
  export let onEnableHistoryWithAudio: () => Promise<void>;
  export let onClearAllHistory: () => Promise<void>;
  export let onSelectHistoryEntry: (id: string) => Promise<void>;
  export let onRemoveHistoryEntry: (id: string) => Promise<void>;

  const pageSize = 20;
  let visibleLimit = pageSize;
  let expandedEntryId: string | null = null;
  let copyingId: string | null = null;
  let copiedId: string | null = null;
  let actionError = "";
  let enablingHistory = false;
  let saveHistoryFailed = false;
  let historyEnabledMessage = "";
  let heading: HTMLHeadingElement;
  let audioId: string | null = null;
  let audioLoading = false;
  let audioPlaying = false;
  let audioRequest: AbortController | null = null;
  let audio: HTMLAudioElement | null = null;
  let audioUrl: string | null = null;

  $: historyBusy = isClearingHistory || historyBusyEntryId !== null;
  $: visibleEntries = historyEntries.slice(0, visibleLimit);
  $: if (expandedEntryId && expandedEntryId !== selectedHistoryEntryId) {
    expandedEntryId = null;
  }
  $: if (audioId && !historyEntries.some((entry) => entry.id === audioId && entry.hasAudio)) {
    stopAudio();
  }

  onDestroy(stopAudio);

  async function enableHistoryWithAudio(event: MouseEvent) {
    if (enablingHistory || settingsSavePending) return;
    const button = event.currentTarget;
    enablingHistory = true;
    saveHistoryFailed = false;
    historyEnabledMessage = "";
    try {
      await onEnableHistoryWithAudio();
      historyEnabledMessage = "Future recordings and their transcripts will be saved here.";
    } catch {
      saveHistoryFailed = true;
    } finally {
      enablingHistory = false;
    }

    await tick();
    if (!saveHistoryFailed && (document.activeElement === document.body || document.activeElement === button)) {
      heading?.focus();
    }
  }

  function toggleDetails(id: string) {
    expandedEntryId = expandedEntryId === id ? null : id;
    if (expandedEntryId) void onSelectHistoryEntry(id);
  }

  async function copyEntry(entry: HistoryEntryViewModel) {
    if (copyingId !== null) return;
    copyingId = entry.id;
    copiedId = null;
    actionError = "";
    try {
      await copyTranscript(entry.text);
      copiedId = entry.id;
    } catch {
      actionError = "Couldn’t copy the transcript. Open the recording to copy the text manually.";
    } finally {
      copyingId = null;
    }
  }

  function stopAudio() {
    audioRequest?.abort();
    audioRequest = null;
    if (audio) {
      audio.onended = audio.onerror = null;
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
      audio = null;
    }
    if (audioUrl) {
      URL.revokeObjectURL(audioUrl);
      audioUrl = null;
    }
    audioId = null;
    audioLoading = audioPlaying = false;
  }

  function showPlaybackError() {
    stopAudio();
    actionError = "Couldn’t play the retained recording. The audio file might be unavailable.";
  }

  async function toggleAudio(id: string) {
    if (audioLoading) return;
    actionError = "";
    if (audioId === id && audio) {
      if (audioPlaying) {
        audio.pause();
        audioPlaying = false;
      } else {
        const currentAudio = audio;
        audioLoading = true;
        try {
          await currentAudio.play();
          if (audio === currentAudio) audioPlaying = true;
        } catch {
          if (audio === currentAudio) showPlaybackError();
        } finally {
          if (audio === currentAudio) audioLoading = false;
        }
      }
      return;
    }

    stopAudio();
    const request = new AbortController();
    audioRequest = request;
    audioId = id;
    audioLoading = true;
    try {
      const wav = await getHistoryAudio(id, request.signal);
      if (request.signal.aborted) return;

      audioUrl = URL.createObjectURL(wav);
      audio = new Audio(audioUrl);
      audio.onended = stopAudio;
      audio.onerror = showPlaybackError;
      await audio.play();
      if (!request.signal.aborted) audioPlaying = true;
    } catch {
      if (!request.signal.aborted) showPlaybackError();
    } finally {
      if (!request.signal.aborted) audioLoading = false;
    }
  }

  async function removeEntry(id: string) {
    const index = visibleEntries.findIndex((entry) => entry.id === id);
    actionError = "";
    if (audioId === id) stopAudio();
    await onRemoveHistoryEntry(id);
    await tick();

    if (document.activeElement === document.body) {
      const next = visibleEntries[index] ?? visibleEntries[index - 1];
      (document.getElementById(`history-row-${next?.id}`) ?? heading).focus();
    }
  }

  async function clearAll() {
    actionError = "";
    stopAudio();
    await onClearAllHistory();
    if (historyEntries.length === 0) {
      visibleLimit = pageSize;
      await tick();
      if (document.activeElement === document.body) heading.focus();
    }
  }

  async function showOlder() {
    const firstOlderEntry = historyEntries[visibleLimit];
    if (!firstOlderEntry) return;
    visibleLimit += pageSize;
    await tick();
    document.getElementById(`history-row-${firstOlderEntry.id}`)?.focus();
  }
</script>

<section class="history-layout" aria-labelledby="history-heading">
  <div class="content">
    <header class="header">
      <div>
        <h2 id="history-heading" tabindex="-1" bind:this={heading}>Recent recordings</h2>
        <p>{visibleLimit === pageSize ? `Last ${pageSize} recordings on this device` : "Recordings on this device"}</p>
      </div>
      {#if historyEntries.length > 0}
        <HistoryActions
          label="History actions"
          disabled={historyBusy}
          actions={[{ label: "Clear all", run: () => void clearAll(), destructive: true }]}
        />
      {/if}
    </header>

    {#if historyError || actionError}
      <p class="message error-copy" role="alert">{historyError || actionError}</p>
    {/if}
    <span class="sr-only" role="status">{copiedId ? "Transcript copied to clipboard." : ""}</span>

    {#if offerHistorySaving || enablingHistory}
      <div class="save-history">
        <div>
          <p class="save-history-title">Recording history is off</p>
          <p class="muted-copy">Keep transcripts and audio from future recordings on this device.</p>
        </div>
        <ControlButton variant="primary" disabled={enablingHistory || settingsSavePending} on:click={enableHistoryWithAudio}>
          {enablingHistory ? "Saving…" : "Enable history and audio"}
        </ControlButton>
      </div>
      {#if saveHistoryFailed}
        <p class="message error-copy" role="alert">Couldn’t enable recording history and audio. Try again.</p>
      {/if}
    {/if}
    <span class="sr-only" role="status">{historyEnabledMessage}</span>

    {#if historyState === "loading" && historyEntries.length === 0}
      <p class="message muted-copy" role="status">Loading history...</p>
    {:else if historyState === "ready" && historyEntries.length === 0 && !offerHistorySaving && !enablingHistory}
      <p class="message muted-copy">No saved transcripts yet.</p>
    {:else if historyEntries.length > 0}
      <ul class="history-list">
        {#each visibleEntries as entry (entry.id)}
          {@const expanded = expandedEntryId === entry.id}
          {@const playing = audioId === entry.id && audioPlaying}
          {@const playbackLabel = entry.hasAudio ? playing ? "Pause recording" : "Play recording" : "Audio unavailable"}
          {@const copyLabel = copiedId === entry.id ? "Copied transcript" : "Copy transcript"}
          <li class="history-item">
            <div class="history-row">
              <button
                id={`history-row-${entry.id}`}
                class="history-entry"
                type="button"
                aria-label={entry.preview}
                aria-describedby={`history-date-${entry.id}`}
                aria-expanded={expanded}
                aria-controls={expanded ? `history-detail-${entry.id}` : undefined}
                on:click={() => toggleDetails(entry.id)}
              >
                <span class="preview" dir="auto">{entry.preview}</span>
                <time id={`history-date-${entry.id}`} datetime={entry.createdAt}>{entry.createdAtLabel}</time>
              </button>

              <div class="row-actions">
                <span class="playback" title={playbackLabel}>
                  <button
                    class="icon-button"
                    type="button"
                    aria-label={playbackLabel}
                    aria-busy={audioId === entry.id && audioLoading}
                    disabled={!entry.hasAudio || (audioLoading && audioId !== entry.id)}
                    on:click={() => void toggleAudio(entry.id)}
                  >
                    <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                      {#if playing}
                        <path d="M4.25 3.5h2.5v9h-2.5zm5 0h2.5v9h-2.5z" />
                      {:else}
                        <path d="M4.5 3.9a.75.75 0 0 1 1.15-.64l6.15 4.1a.77.77 0 0 1 0 1.28l-6.15 4.1a.75.75 0 0 1-1.15-.64z" />
                      {/if}
                    </svg>
                  </button>
                </span>
                <button
                  class="icon-button"
                  type="button"
                  aria-label={copyLabel}
                  title={copyLabel}
                  aria-busy={copyingId === entry.id}
                  disabled={(copyingId !== null && copyingId !== entry.id) || entry.text.trim() === ""}
                  on:click={() => void copyEntry(entry)}
                >
                  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    {#if copiedId === entry.id}
                      <path d="m3.5 8.5 3 3 6-6.5" />
                    {:else}
                      <rect x="2" y="5" width="9" height="9" rx="2.5" />
                      <path d="M5 5V4.5A2.5 2.5 0 0 1 7.5 2h4A2.5 2.5 0 0 1 14 4.5v4a2.5 2.5 0 0 1-2.5 2.5H11" />
                    {/if}
                  </svg>
                </button>
                <HistoryActions
                  label="Recording actions"
                  disabled={historyBusy}
                  actions={[
                    { label: expanded ? "Hide transcript" : "View transcript", run: () => toggleDetails(entry.id) },
                    { label: "Delete from history", run: () => void removeEntry(entry.id), destructive: true }
                  ]}
                />
              </div>
            </div>

            {#if expanded}
              <div class="history-detail" id={`history-detail-${entry.id}`}>
                {#if selectedHistoryEntryId === entry.id && historyDetailState === "loading"}
                  <p class="muted-copy" role="status">Loading transcript details...</p>
                {:else if selectedHistoryEntryId === entry.id && historyDetailState === "error"}
                  <p class="error-copy" role="alert">{historyDetailError}</p>
                {:else if selectedHistoryEntry?.id === entry.id}
                  <div class="history-detail-meta">
                    <span>{entry.providerLabel}</span>
                    <span>{entry.durationLabel}</span>
                    <span>{entry.languageLabel}</span>
                    <span>{entry.clipboardLabel}</span>
                    <span>{selectedHistoryEntry.audioDeleted ? "Deleted after transcription" : entry.audioLabel}</span>
                  </div>
                  {#if selectedHistoryEntry.error}
                    <p class="error-copy">{selectedHistoryEntry.error}</p>
                  {/if}
                  {#if selectedHistoryEntry.audioPath}
                    <p class="detail-path">{selectedHistoryEntry.audioPath}</p>
                  {/if}
                  <pre>{selectedHistoryEntry.text}</pre>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if historyEntries.length > visibleLimit}
        <button class="older" type="button" on:click={showOlder}>Show older recordings</button>
      {/if}
    {/if}
  </div>
</section>

<style>
  .history-layout {
    --history-background: #000;
    --history-line: #1e1e1e;
    --history-muted: #a6a6a6;
    flex: 1;
    min-height: 0;
    padding: 1rem clamp(1rem, 4.7%, 2.25rem) 1.25rem;
    overflow-y: auto;
    background: var(--history-background);
  }

  :global(:root[data-theme="light"]) .history-layout {
    --history-background: var(--canvas);
    --history-line: var(--line);
    --history-muted: var(--muted);
  }

  .content {
    max-width: 52rem;
    margin-inline: auto;
  }

  .header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem 1rem;
    padding-bottom: 0.65rem;
    border-bottom: 1px solid var(--history-line);
  }

  h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 500;
    line-height: 1.4;
  }

  .header p {
    margin: 0.15rem 0 0;
    color: var(--history-muted);
    font-size: 0.9rem;
    line-height: 1.4;
  }

  .history-list {
    list-style: none;
    padding: 0;
    margin: 0;
  }

  .save-history {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem 1rem;
    margin-block: 0.8rem;
    padding: 0.75rem 1rem;
    border: 1px solid var(--history-line);
    border-radius: 0.45rem;
    font-size: 0.875rem;
    line-height: 1.4;
  }

  .save-history p {
    margin: 0;
  }

  .save-history .save-history-title {
    margin-bottom: 0.2rem;
    font-weight: 600;
  }

  .history-item {
    border-bottom: 1px solid var(--history-line);
  }

  .history-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    min-height: 4.125rem;
    gap: clamp(0.5rem, 8vw, 4.5rem);
  }

  .history-entry {
    display: grid;
    min-width: 0;
    gap: 0.3rem;
    padding: 0.6rem 0;
    border-radius: 0.25rem;
    text-align: start;
    font-size: 0.9rem;
    line-height: 1.35;
  }

  .preview {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  time,
  .muted-copy {
    color: var(--history-muted);
  }

  .row-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .playback {
    display: inline-flex;
  }

  .icon-button {
    display: grid;
    width: 1.75rem;
    height: 1.75rem;
    place-items: center;
    padding: 0;
    border-radius: 0.4rem;
    color: var(--history-muted);
  }

  .icon-button:hover:not(:disabled) {
    color: var(--ink);
    background: var(--hover);
  }

  .icon-button:disabled {
    opacity: 0.4;
  }

  .history-detail {
    padding: 0.8rem 1rem;
    margin-bottom: 0.75rem;
    border-radius: 0.4rem;
    background: var(--surface);
  }

  .history-detail-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem 0.9rem;
    margin-bottom: 0.6rem;
    color: var(--history-muted);
    font-size: 0.8rem;
  }

  .history-detail pre {
    margin: 0;
    font: inherit;
    font-size: 0.9rem;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .detail-path,
  .error-copy {
    margin: 0 0 0.6rem;
    overflow-wrap: anywhere;
    font-size: 0.85rem;
  }

  .detail-path {
    color: var(--history-muted);
  }

  .error-copy {
    color: var(--danger);
  }

  .message {
    margin: 0.8rem 0;
    font-size: 0.9rem;
  }

  .history-detail > .muted-copy {
    margin: 0;
  }

  .older {
    margin-top: 0.75rem;
    padding: 0.45rem 0.75rem;
    border-radius: 0.45rem;
    background: var(--surface);
    font-size: 0.875rem;
  }

  .older:hover {
    background: var(--hover);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (max-width: 480px) {
    .history-row,
    .row-actions {
      gap: 0.25rem;
    }
  }
</style>
