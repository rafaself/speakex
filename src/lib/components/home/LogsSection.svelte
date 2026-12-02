<script lang="ts">
  import type { ErrorLogEntry } from "$lib/native/logs";

  export let logsState: "loading" | "ready" | "error" = "loading";
  export let logsError = "";
  export let logsEntries: ErrorLogEntry[] = [];
  export let isClearingLogs = false;
  export let onClearAllLogs: () => void;

  function formatTimestamp(value: string) {
    const date = new Date(value);

    if (Number.isNaN(date.getTime())) {
      return value;
    }

    return new Intl.DateTimeFormat(undefined, {
      dateStyle: "medium",
      timeStyle: "short"
    }).format(date);
  }

  function formatScope(value: string) {
    return value.charAt(0).toUpperCase() + value.slice(1);
  }
</script>

<div class="logs-content">
  <div class="log-actions">
    <button class="voice-btn" type="button" on:click={onClearAllLogs} disabled={isClearingLogs || logsEntries.length === 0}>
      {isClearingLogs ? "Clearing..." : "Clear all"}
    </button>
  </div>

  {#if logsState === "loading"}
    <p class="muted-copy">Loading error logs...</p>
  {:else if logsState === "error"}
    <p class="error-copy">{logsError}</p>
  {:else if logsEntries.length === 0}
    <p class="muted-copy">No persisted errors yet.</p>
  {:else}
    <div class="logs-list">
      {#each logsEntries as entry}
        <article class="log-card">
          <div class="log-card-header">
            <div>
              <h3 class="log-summary">{entry.summary}</h3>
              <div class="log-meta">{formatTimestamp(entry.createdAt)}</div>
            </div>
            <div class="log-tags">
              <span class="log-tag">{formatScope(entry.scope)}</span>
              <span class="log-tag">{entry.source}</span>
            </div>
          </div>
          <pre class="log-detail">{entry.detail}</pre>
        </article>
      {/each}
    </div>
  {/if}
</div>

<style>
  .logs-content {
    margin-top: 1rem;
    overflow-wrap: anywhere;
  }

  .log-actions {
    display: flex;
    justify-content: flex-end;
    margin-bottom: 1rem;
  }

  .muted-copy {
    color: var(--muted);
    margin: 0.35rem 0 0;
  }

  .error-copy {
    color: var(--danger);
    margin: 0;
  }

  .logs-list {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .log-card {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 1rem;
  }

  .log-card-header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
  }

  .log-summary {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .log-meta {
    margin-top: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .log-tags {
    display: flex;
    gap: 0.45rem;
    flex-wrap: wrap;
  }

  .log-tag {
    font-size: 0.75rem;
    color: var(--ink);
    background: var(--hover);
    border-radius: 999px;
    padding: 0.2rem 0.55rem;
  }

  .log-detail {
    margin: 0.9rem 0 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: inherit;
    font-size: 0.92rem;
    color: var(--ink);
    line-height: 1.5;
  }

  .voice-btn {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    background: var(--field);
    padding: 0.4rem 0.8rem;
    border-radius: 20px;
    font-size: 0.85rem;
    font-weight: 600;
    transition: background 0.2s;
    color: var(--ink);
  }

  .voice-btn:hover:not(:disabled) {
    background: var(--hover);
  }

  .voice-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
