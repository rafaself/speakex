<script lang="ts">
  import { onMount, tick } from "svelte";
  import "../app.css";
  import Sidebar from "$lib/components/app-shell/Sidebar.svelte";
  import HistorySection from "$lib/components/home/HistorySection.svelte";
  import LogsSection from "$lib/components/home/LogsSection.svelte";
  import RecordingSection from "$lib/components/home/RecordingSection.svelte";
  import SettingsLayout from "$lib/components/home/SettingsLayout.svelte";
  import SettingsSection from "$lib/components/home/SettingsSection.svelte";
  import Onboarding from "$lib/components/onboarding/Onboarding.svelte";
  import { createHistoryController } from "$lib/features/history/controller";
  import { mapHistoryEntry } from "$lib/features/history/presenters";
  import type { HistoryEntryViewModel } from "$lib/features/history/types";
  import { createLogsController } from "$lib/features/logs/controller";
  import { readOnboardingProgress, saveOnboardingProgress, type OnboardingProgress } from "$lib/features/onboarding/progress";
  import { createRecorderWorkspace } from "$lib/features/recording/workspace";
  import type { SettingsSectionId } from "$lib/features/settings/navigation";
  import { readTheme, saveTheme, type Theme } from "$lib/features/settings/theme";
  import { createSettingsWorkspace, labelAutoDetectLanguage } from "$lib/features/settings/workspace";
  import type { HistoryTranscription } from "$lib/native/history";
  import { createErrorLog, type ErrorLogEntry } from "$lib/native/logs";
  import { connectWindowChrome } from "$lib/native/window";
  import type { AppSection } from "$lib/types/app-shell";

  let activeSection: AppSection = "recording";
  let activeSettingsSection: SettingsSectionId = "transcription";
  let theme = readTheme();
  let onboardingProgress = readOnboardingProgress();
  let mounted = false;
  let historyState: "loading" | "ready" | "error" = "loading";
  let historyEntries: HistoryEntryViewModel[] = [];
  let historyError = "";
  let historyDetailState: "idle" | "loading" | "ready" | "error" = "idle";
  let historyDetailError = "";
  let historyBusyEntryId: string | null = null;
  let isClearingHistory = false;
  let selectedHistoryEntryId: string | null = null;
  let selectedHistoryEntry: HistoryTranscription | null = null;
  let logsState: "loading" | "ready" | "error" = "loading";
  let logsEntries: ErrorLogEntry[] = [];
  let logsError = "";
  let isClearingLogs = false;
  let windowChrome: ReturnType<typeof connectWindowChrome> = null;
  let isWindowMaximized = false;

  const historyController = createHistoryController({
    getHistoryState: () => historyState,
    setHistoryState: (state) => {
      historyState = state;
    },
    setHistoryEntries: (entries) => {
      historyEntries = entries;
    },
    getHistoryEntries: () => historyEntries,
    setHistoryError: (message) => {
      historyError = message;
    },
    setHistoryDetailState: (state) => {
      historyDetailState = state;
    },
    getHistoryDetailState: () => historyDetailState,
    setHistoryDetailError: (message) => {
      historyDetailError = message;
    },
    setHistoryBusyEntryId: (id) => {
      historyBusyEntryId = id;
    },
    getHistoryBusyEntryId: () => historyBusyEntryId,
    setIsClearingHistory: (value) => {
      isClearingHistory = value;
    },
    getIsClearingHistory: () => isClearingHistory,
    setSelectedHistoryEntryId: (id) => {
      selectedHistoryEntryId = id;
    },
    getSelectedHistoryEntryId: () => selectedHistoryEntryId,
    setSelectedHistoryEntry: (entry) => {
      selectedHistoryEntry = entry;
    },
    getSelectedHistoryEntry: () => selectedHistoryEntry,
    mapHistoryEntry,
    reportErrorLog
  });

  const logsController = createLogsController({
    setLogsState: (state) => {
      logsState = state;
    },
    setLogsEntries: (entries) => {
      logsEntries = entries;
    },
    getLogsEntries: () => logsEntries,
    setLogsError: (message) => {
      logsError = message;
    },
    setIsClearingLogs: (value) => {
      isClearingLogs = value;
    },
    getIsClearingLogs: () => isClearingLogs
  });

  async function reportErrorLog(entry: { scope: string; summary: string; detail: string }) {
    const detail = entry.detail.trim();

    if (detail === "") {
      return;
    }

    try {
      await createErrorLog({
        ...entry,
        source: "frontend"
      });

      if (activeSection === "settings" && activeSettingsSection === "diagnostics") {
        await logsController.loadErrorLogs();
      }
    } catch {
      console.warn("SpeakeX could not save an error log.");
    }
  }

  const settings = createSettingsWorkspace({
    syncIdleRecorder: () => recorder.syncIfIdle(),
    reportErrorLog
  });
  const recorder = createRecorderWorkspace({
    preferences: settings.recordingPreferences,
    refreshProviderReadiness: settings.refreshProviderReadiness,
    loadHistoryEntries: historyController.loadHistoryEntries,
    reportErrorLog
  });
  const settingsView = settings.view;
  const recorderView = recorder.view;

  $: detectedLanguage = $recorderView.detectedLanguage ??
    selectedHistoryEntry?.language ?? historyEntries[0]?.languageLabel ?? null;
  $: canTestShortcut = $settingsView.activeRecordingShortcut !== null &&
    !$settingsView.props.isRecordingShortcutBusy && $recorderView.recorderIdle;
  $: meterEnabled = onboardingProgress.exit === null
    ? onboardingProgress.step === 1
    : activeSection === "recording";
  $: if (mounted) recorder.setMeterEnabled(meterEnabled);
  $: if (typeof document !== "undefined") document.documentElement.dataset.theme = theme;

  onMount(() => {
    const unlisten = settings.listenForChanges();
    windowChrome = connectWindowChrome(
      (maximized) => { isWindowMaximized = maximized; },
      () => console.warn("SpeakeX could not update window controls.")
    );

    void settings.initialize();
    void recorder.initialize();
    mounted = true;
    void historyController.loadHistoryEntries();

    return () => {
      windowChrome?.disconnect();
      unlisten();
      recorder.setMeterEnabled(false);
      recorder.dispose();
    };
  });

  function showSection(section: AppSection) {
    activeSection = section;
    if (section === "settings" && activeSettingsSection === "diagnostics") {
      void logsController.loadErrorLogs();
    }
  }

  function showSettingsSection(section: SettingsSectionId) {
    if (activeSection === "settings" && activeSettingsSection === section) return;

    activeSettingsSection = section;
    showSection("settings");
  }

  function updateOnboardingProgress(progress: OnboardingProgress) {
    onboardingProgress = progress;
    saveOnboardingProgress(progress);
  }

  async function exitOnboarding(exit: "deferred" | "completed") {
    showSection("recording");
    updateOnboardingProgress({ ...onboardingProgress, exit });
    await tick();
    document.getElementById("recorder-heading")?.focus();
  }

  async function openFirstSteps() {
    updateOnboardingProgress({
      ...onboardingProgress,
      step: onboardingProgress.exit === "completed" ? 0 : onboardingProgress.step,
      exit: null
    });
    await tick();
    document.querySelector<HTMLElement>(".onboarding h1")?.focus();
  }

  function changeTheme(nextTheme: Theme) {
    theme = nextTheme;
    saveTheme(nextTheme);
  }
</script>

<svelte:head>
  <title>SpeakeX — Local-first Transcription</title>
  <meta
    name="description"
    content="SpeakeX desktop app with local recording, selectable transcription providers, retry guidance, privacy-safe hidden-window notifications, history, and settings."
  />
</svelte:head>

<main class="app-shell" class:onboarding-open={onboardingProgress.exit === null}>
  <header class="window-titlebar">
    <button
      class="window-drag-region"
      type="button"
      aria-label="Move window"
      on:mousedown={() => windowChrome?.startDragging()}
      on:dblclick={() => windowChrome?.toggleMaximize()}
    >
      <img class="window-icon" src="/app-icon.svg" alt="" />
      <span class="window-title">SpeakeX</span>
    </button>

    <div class="window-controls">
      <button class="window-control" type="button" aria-label="Minimize window" on:click={() => windowChrome?.minimize()}>
        <span class="window-control-icon window-control-icon-minimize" aria-hidden="true"></span>
      </button>
      <button class="window-control" type="button" aria-label="Toggle maximize window" on:click={() => windowChrome?.toggleMaximize()}>
        <span class:window-control-icon={true} class:window-control-icon-maximize={!isWindowMaximized} class:window-control-icon-restore={isWindowMaximized} aria-hidden="true"></span>
      </button>
      <button class="window-control window-control-close" type="button" aria-label="Close window" on:click={() => windowChrome?.close()}>
        <span class="window-control-icon window-control-icon-close" aria-hidden="true"></span>
      </button>
    </div>
  </header>

  {#if onboardingProgress.exit === null}
    <Onboarding
      progress={onboardingProgress}
      {settings}
      {recorder}
      onProgress={updateOnboardingProgress}
      onExit={exitOnboarding}
    />
  {:else}
    <Sidebar
      currentSection={activeSection}
      onSelectSection={showSection}
    />

    <section class="workspace">
      {#if $recorderView.shortcutHistoryWarning}
        <div class="history-warning">
          <div role="alert">
            <strong>{$recorderView.shortcutHistoryWarning.title}</strong>
            <p>{$recorderView.shortcutHistoryWarning.body}</p>
          </div>
          <div class="history-warning-actions">
            {#if activeSection !== "recording"}
              <button type="button" on:click={() => showSection("recording")}>Open Recorder</button>
            {/if}
            <button type="button" on:click={recorder.dismissShortcutHistoryWarning}>Dismiss</button>
          </div>
        </div>
      {/if}
      {#if activeSection === "recording"}
        <RecordingSection
          {...$recorderView.props}
          {...recorder.actions}
          setup={$settingsView.recorderSetup}
          providerError={$settingsView.props.providerCatalogError}
          providerKey={$settingsView.providerKey}
          onInstallWhisperModel={settings.actions.onInstallWhisperModel}
          onEditProviderApiKey={settings.actions.onEditProviderApiKey}
          onSubmitProviderApiKey={settings.actions.onSubmitProviderApiKey}
          onOpenSettings={() => showSettingsSection("transcription")}
        />
      {:else if activeSection === "history"}
        <HistorySection
          historyState={historyState}
          historyError={historyError}
          historyEntries={historyEntries}
          historyDetailState={historyDetailState}
          historyDetailError={historyDetailError}
          isClearingHistory={isClearingHistory}
          historyBusyEntryId={historyBusyEntryId}
          selectedHistoryEntryId={selectedHistoryEntryId}
          selectedHistoryEntry={selectedHistoryEntry}
          onClearAllHistory={historyController.clearAllHistory}
          onSelectHistoryEntry={historyController.selectHistoryEntry}
          onRemoveHistoryEntry={historyController.removeHistoryEntry}
        />
      {:else if activeSection === "settings"}
        <SettingsLayout
          section={activeSettingsSection}
          status={$settingsView.props.settingsStatusMessage}
          onSelectSection={showSettingsSection}
        >
          {#if activeSettingsSection === "diagnostics"}
            <LogsSection
              {logsState}
              {logsError}
              {logsEntries}
              {isClearingLogs}
              onClearAllLogs={logsController.clearAllErrorLogs}
            />
          {:else}
            {#key activeSettingsSection}
              <SettingsSection
                section={activeSettingsSection}
                {...$settingsView.props}
                {...settings.actions}
                {...$recorderView.microphone}
                {theme}
                onUpdateTheme={changeTheme}
                onOpenFirstSteps={openFirstSteps}
                languageOptions={labelAutoDetectLanguage($settingsView, detectedLanguage)}
                canTestRecordingShortcut={canTestShortcut}
              />
            {/key}
          {/if}
        </SettingsLayout>
      {/if}
    </section>
  {/if}
</main>

<style>
  :global(.app-root) {
    display: contents;
  }

  :global(body) {
    margin: 0;
    min-width: 320px;
    min-height: 100vh;
    font-family:
      Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    background: var(--canvas);
    color: var(--ink);
  }

  :global(button) {
    appearance: none;
    -webkit-appearance: none;
    font: inherit;
    border: none;
    background: transparent;
    color: inherit;
    box-shadow: none;
  }

  :global(button:not(:disabled)),
  :global(select:not(:disabled)),
  :global(summary) {
    cursor: pointer;
  }

  :global(button:disabled),
  :global(select:disabled) {
    cursor: default;
  }

  :global(:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .app-shell {
    height: 100vh;
    display: grid;
    grid-template-columns: 60px minmax(0, 1fr);
    grid-template-rows: 44px minmax(0, 1fr);
    box-sizing: border-box;
    overflow: hidden;
  }

  .window-titlebar {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: stretch;
    min-height: 44px;
    background: var(--chrome);
    border-bottom: 1px solid var(--line);
  }

  .window-drag-region {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0 1rem;
    text-align: left;
    user-select: none;
    cursor: default;
  }

  .window-title {
    font-size: 0.95rem;
    font-weight: 600;
    letter-spacing: 0.01em;
    color: var(--ink);
  }

  .window-icon {
    width: 1.4rem;
    height: 1.4rem;
    flex: none;
  }

  .window-controls {
    display: flex;
    align-items: stretch;
  }

  .window-control {
    width: 46px;
    min-width: 46px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    cursor: default;
    transition:
      background-color 140ms ease,
      color 140ms ease;
  }

  .window-control:hover {
    background: var(--hover);
    color: var(--ink);
  }

  .window-control-close:hover {
    background: #b72330;
    color: #ffffff;
  }

  .window-control-icon {
    position: relative;
    display: inline-block;
    width: 12px;
    height: 12px;
  }

  .window-control-icon-minimize::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 2px;
    border-top: 1.5px solid currentColor;
  }

  .window-control-icon-maximize::before {
    content: "";
    position: absolute;
    inset: 1px;
    border: 1.5px solid currentColor;
  }

  .window-control-icon-restore::before,
  .window-control-icon-restore::after {
    content: "";
    position: absolute;
    border: 1.5px solid currentColor;
    background: var(--chrome);
  }

  .window-control-icon-restore::before {
    width: 7px;
    height: 7px;
    top: 0;
    right: 0;
  }

  .window-control-icon-restore::after {
    width: 7px;
    height: 7px;
    left: 0;
    bottom: 0;
  }

  .window-control-icon-close::before,
  .window-control-icon-close::after {
    content: "";
    position: absolute;
    top: 5px;
    left: 0;
    width: 12px;
    border-top: 1.5px solid currentColor;
  }

  .window-control-icon-close::before {
    transform: rotate(45deg);
  }

  .window-control-icon-close::after {
    transform: rotate(-45deg);
  }

  .workspace {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: auto;
    position: relative;
    background: var(--canvas);
  }

  .history-warning {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    flex: 0 0 auto;
    gap: 0.6rem 1rem;
    padding: 0.65rem 1rem;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    font-size: 0.85rem;
  }

  .history-warning strong { color: var(--warning); }
  .history-warning p { margin: 0.2rem 0 0; color: var(--muted); }
  .history-warning-actions { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  .history-warning button {
    padding: 0.35rem 0.65rem;
    border: 1px solid var(--field-border);
    border-radius: 0.5rem;
  }
  .history-warning button:hover { background: var(--hover); }

  @media (max-width: 650px) {
    .app-shell {
      grid-template-columns: 1fr;
      grid-template-rows: 44px auto minmax(0, 1fr);
    }

    .app-shell.onboarding-open {
      grid-template-rows: 44px minmax(0, 1fr);
    }
  }
</style>
