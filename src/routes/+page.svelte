<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { get } from "svelte/store";

  import Sidebar from "$lib/components/app-shell/Sidebar.svelte";
  import { connectWindowChrome } from "$lib/native/window";
  import HistorySection from "$lib/components/home/HistorySection.svelte";
  import LogsSection from "$lib/components/home/LogsSection.svelte";
  import RecordingSection from "$lib/components/home/RecordingSection.svelte";
  import SettingsSection from "$lib/components/home/SettingsSection.svelte";
  import { buildIdleAppStatus } from "$lib/features/home/idle-status";
  import {
    buildRecordingShortcutStatusMessage,
    buildWhisperLanguageOptions,
    formatDuration,
    formatFileName,
    resolveLanguageOptionLabel,
    type ShortcutActionState
  } from "$lib/features/home/presenters";
  import { createHistoryController } from "$lib/features/history/controller";
  import { createLogsController } from "$lib/features/logs/controller";
  import { mapHistoryEntry } from "$lib/features/history/presenters";
  import type { HistoryEntryViewModel } from "$lib/features/history/types";
  import { createRecordingController } from "$lib/features/recording/controller";
  import { collectOutcomeWarnings } from "$lib/features/recording/status";
  import { createSettingsController } from "$lib/features/settings/controller";
  import { type HistoryTranscription } from "$lib/native/history";
  import { createErrorLog, type ErrorLogEntry } from "$lib/native/logs";
  import { listTranscriptionProviders, type ModelDownloadProgress } from "$lib/native/settings";
  import type { TranscriptionProvider } from "$lib/settings/schema";
  import { listenForRecordingShortcutChanges, type RecordingShortcutStatus } from "$lib/native/shortcut";
  import {
    type ActiveRecordingSession,
    type RecordingInputDevice,
    type RecordingStatus
  } from "$lib/native/recording";
  import {
    type CompletedTranscriptionStatus,
    type RecordingSubmission,
    type RunCompletedRecordingTranscriptionResult,
    type Transcript
  } from "$lib/native/transcription";
  import {
    activeSection,
    appStatus,
    createRecordingInputOptions,
    autoDetectLanguage,
    cloudLanguageOptions,
    resolveRecordingInput,
    settingsDraft
  } from "$lib/stores/app-shell";
  import type {
    AppSection,
    ProviderSetupActionState,
    ProviderReadinessState,
    RecordedAudioMetadata
  } from "$lib/types/app-shell";

  type SettingsState = "idle" | "loading" | "saving" | "error";
  type HistoryState = "loading" | "ready" | "error";
  type HistoryDetailState = "idle" | "loading" | "ready" | "error";
  type LogsState = "loading" | "ready" | "error";
  type RecordingDevicesState = "loading" | "ready" | "error";
  type RecordingCommandState = "starting" | "stopping" | "cancelling" | null;
  type TranscriptionCommandState = "manual" | null;

  const fallbackRecordingLimitMs = 15 * 60 * 1000;
  const hiddenManualNotificationCompletedMessage =
    "If SpeakEx was hidden when this transcription finished, you may also have seen a desktop notification.";
  const hiddenManualNotificationFailedMessage =
    "If SpeakEx was hidden when this transcription failed, you may also have seen a generic desktop notification. The detailed error stays in SpeakEx.";
  const defaultWindowTitle = "SpeakEx";

  let settingsState: SettingsState = "loading";
  let settingsError = "";
  let transcriptionProviders: TranscriptionProvider[] = [];
  let providerCatalogError = "";
  let completedTranscriptionStatus: CompletedTranscriptionStatus | null = null;
  let providerApiKeyDraft = "";
  let providerReady = false;
  let providerReadinessState: ProviderReadinessState = "loading";
  let providerSetupActionState: ProviderSetupActionState = "checking";
  let providerSetupStatusDetail = "";
  let whisperModelDownload: ModelDownloadProgress | null = null;
  let recordingShortcutDraft = "";
  let recordingShortcutStatus: RecordingShortcutStatus | null = null;
  let recordingShortcutActionState: ShortcutActionState = "loading";
  let recordingShortcutError = "";
  let historyState: HistoryState = "loading";
  let historyEntries: HistoryEntryViewModel[] = [];
  let historyError = "";
  let historyDetailState: HistoryDetailState = "idle";
  let historyDetailError = "";
  let historyBusyEntryId: string | null = null;
  let isClearingHistory = false;
  let selectedHistoryEntryId: string | null = null;
  let selectedHistoryEntry: HistoryTranscription | null = null;
  let logsState: LogsState = "loading";
  let logsEntries: ErrorLogEntry[] = [];
  let logsError = "";
  let isClearingLogs = false;
  let activeTranscriptionCommand: TranscriptionCommandState = null;
  let latestTranscript: Transcript | null = null;
  let editedTranscriptText = "";
  let latestManualTranscriptionResult: RunCompletedRecordingTranscriptionResult | null = null;
  let latestCompletedRecordingMetadata: RecordedAudioMetadata | null = null;
  let recordingDevicesState: RecordingDevicesState = "loading";
  let recordingDevicesError = "";
  let availableRecordingDevices: RecordingInputDevice[] = [];
  let recordingCommandState: RecordingCommandState = null;
  let activeRecordingSession: ActiveRecordingSession | null = null;
  let latestRecordingStatus: RecordingStatus | null = null;
  let windowChrome: ReturnType<typeof connectWindowChrome> = null;
  let isWindowMaximized = false;

  $: recordingInputOptions = createRecordingInputOptions(availableRecordingDevices);
  $: selectedMicrophone = resolveRecordingInput(availableRecordingDevices, $settingsDraft.selectedMicrophone);
  $: whisperLanguageOptions = buildWhisperLanguageOptions(
    transcriptionProviders.find((provider) => provider.id === "local-whisper")?.languageHints ?? []
  );
  $: useWhisperLanguage = $settingsDraft.provider === "local-whisper";
  $: selectedLanguage = useWhisperLanguage ? $settingsDraft.whisperLanguage : $settingsDraft.defaultLanguage;
  $: detectedLanguageCode =
    latestTranscript?.language ??
    latestManualTranscriptionResult?.transcript.language ??
    selectedHistoryEntry?.language ??
    historyEntries[0]?.languageLabel ??
    null;
  $: detectedLanguageLabel = resolveLanguageOptionLabel(
    detectedLanguageCode, [...cloudLanguageOptions, ...whisperLanguageOptions]
  );
  $: transcriptLanguage = resolveLanguageOptionLabel(
    latestTranscript?.language ?? null, [...cloudLanguageOptions, ...whisperLanguageOptions]
  ) ?? latestTranscript?.language ?? null;
  $: transcriptProviderLabel = transcriptionProviders.find((provider) => provider.id === latestTranscript?.provider)?.label
    ?? latestTranscript?.provider ?? "";
  $: settingsLanguageOptions = (useWhisperLanguage
    ? [autoDetectLanguage, ...whisperLanguageOptions]
    : cloudLanguageOptions
  ).map((option) =>
    option.value === "auto" && detectedLanguageLabel !== null
      ? { ...option, label: `Auto-detect (${detectedLanguageLabel})` }
      : option
  );
  $: selectedMicrophoneLabel = selectedMicrophone?.label ?? "No microphone";
  $: isRunningTranscription = activeTranscriptionCommand !== null;
  $: microphoneFallbackMessage =
    selectedMicrophone && $settingsDraft.selectedMicrophone !== "default" &&
    selectedMicrophone.name !== $settingsDraft.selectedMicrophone
      ? `Saved microphone disconnected. Using ${selectedMicrophone.label}.`
      : "";
  $: recordingDevicesStatusMessage =
    recordingDevicesState === "loading"
      ? "Loading available microphones…"
      : recordingDevicesState === "error"
        ? recordingDevicesError
        : !selectedMicrophone
          ? "No microphones are available right now."
          : microphoneFallbackMessage ||
            `${recordingInputOptions.length} microphone${recordingInputOptions.length === 1 ? "" : "s"} ready to use.`;
  $: settingsStatusMessage =
    settingsState === "loading"
      ? "Loading saved preferences…"
      : settingsState === "saving"
        ? "Saving changes locally…"
        : settingsState === "error"
          ? settingsError
          : "Preferences are stored locally and secrets stay in the OS keychain.";
  $: selectedProvider = transcriptionProviders.find((provider) => provider.id === $settingsDraft.provider);
  $: isProviderSetupChanging =
    providerSetupActionState === "saving" || providerSetupActionState === "clearing" || whisperModelDownload !== null;
  $: isProviderSetupBusy = providerSetupActionState === "checking" || isProviderSetupChanging;
  $: providerApiKeyPrimaryActionLabel =
    providerSetupActionState === "saving"
      ? providerReady
        ? "Replacing…"
        : "Saving…"
      : providerReady
        ? "Replace saved key"
        : "Save key";
  $: providerApiKeyStatusMessage =
    providerSetupActionState === "checking"
      ? "Checking the OS keychain for a saved API key…"
      : providerSetupActionState === "saving"
        ? "Saving the API key to the OS keychain…"
        : providerSetupActionState === "clearing"
          ? "Clearing the API key from the OS keychain…"
          : providerSetupStatusDetail;
  $: savedRecordingShortcut = $settingsDraft.shortcut;
  $: normalizedRecordingShortcutDraft = recordingShortcutDraft.trim();
  $: usesDesktopShortcutSetup = recordingShortcutStatus?.backend === "waylandPortal";
  $: suggestedRecordingShortcut = usesDesktopShortcutSetup
    ? savedRecordingShortcut ?? recordingShortcutStatus?.requestedShortcut ?? "Ctrl+Alt+A"
    : null;
  $: isRecordingShortcutBusy =
    recordingShortcutActionState === "loading" ||
    recordingShortcutActionState === "applying" ||
    recordingShortcutActionState === "reapplying" ||
    recordingShortcutActionState === "clearing" ||
    recordingShortcutStatus?.state === "registering";
  $: activeRecordingShortcut =
    recordingShortcutStatus?.state === "active"
      ? (recordingShortcutStatus.activeShortcut ?? recordingShortcutStatus.requestedShortcut)
      : null;
  $: canSubmitRecordingShortcut =
    !isRecordingShortcutBusy &&
    (usesDesktopShortcutSetup
      ? recordingShortcutStatus?.state !== "active" ||
        (normalizedRecordingShortcutDraft !== "" && normalizedRecordingShortcutDraft !== recordingShortcutStatus.requestedShortcut)
      : normalizedRecordingShortcutDraft.length > 0 &&
        (normalizedRecordingShortcutDraft !== savedRecordingShortcut ||
          recordingShortcutStatus?.state !== "active" ||
          (recordingShortcutStatus.activeShortcut ?? recordingShortcutStatus.requestedShortcut) !==
            normalizedRecordingShortcutDraft));
  $: canClearRecordingShortcut =
    !isRecordingShortcutBusy &&
    (savedRecordingShortcut !== null ||
      normalizedRecordingShortcutDraft.length > 0 ||
      (usesDesktopShortcutSetup
        ? recordingShortcutStatus?.state === "active"
        : Boolean(recordingShortcutStatus?.activeShortcut ?? recordingShortcutStatus?.requestedShortcut)));
  $: recordingShortcutPrimaryActionLabel =
    usesDesktopShortcutSetup
      ? isRecordingShortcutBusy ? "Waiting for desktop…" : "Enable global shortcut"
      : recordingShortcutActionState === "applying" ? "Saving and activating…" : "Save and activate";
  $: recordingShortcutStatusMessage = buildRecordingShortcutStatusMessage(
    recordingShortcutActionState,
    recordingShortcutStatus,
    savedRecordingShortcut,
    recordingShortcutError
  );
  $: transcribableRecordedAudio = $appStatus.recordedAudio;
  $: displayedRecordedAudio = transcribableRecordedAudio ?? latestCompletedRecordingMetadata;
  $: canStartRecording =
    recordingDevicesState === "ready" &&
    recordingCommandState === null &&
    activeRecordingSession === null &&
    !isRunningTranscription &&
    selectedMicrophone !== undefined;
  $: canDiscardRecording =
    (activeRecordingSession !== null || transcribableRecordedAudio !== null) &&
    recordingCommandState === null &&
    !isRunningTranscription;
  $: canConfirmRecordingAndTranscribe =
    activeRecordingSession !== null &&
    recordingCommandState === null &&
    !isRunningTranscription;
  $: readyProvider =
    selectedProvider && providerReady &&
    providerReadinessState === "present" && !isProviderSetupBusy &&
    settingsState !== "loading" && settingsState !== "saving"
      ? selectedProvider
      : null;
  $: canRetryLocalSteps = completedTranscriptionStatus?.canRetryLocalSteps ?? Boolean(
    latestManualTranscriptionResult?.historyError || latestManualTranscriptionResult?.audioDeleteError
  );
  $: attemptedProvider = completedTranscriptionStatus?.attemptedProvider ?? null;
  $: switchingProvider =
    attemptedProvider !== null && selectedProvider !== undefined && attemptedProvider !== selectedProvider.id;
  $: manualSubmission = (
    canRetryLocalSteps
      ? { kind: "retryLocal" }
      : readyProvider && switchingProvider && completedTranscriptionStatus?.hasAudio
        ? { kind: "switchProvider", provider: readyProvider.id }
        : readyProvider && !switchingProvider && !completedTranscriptionStatus?.hasResult &&
            (completedTranscriptionStatus?.hasAudio ?? true)
          ? { kind: "transcribe", expectedProvider: readyProvider.id }
          : null
  ) satisfies RecordingSubmission | null;
  $: canRunManualTranscription =
    transcribableRecordedAudio !== null && manualSubmission !== null &&
    activeRecordingSession === null && recordingCommandState === null && !isRunningTranscription;
  $: hasTranscribableRecordedAudio = transcribableRecordedAudio !== null;
  $: canRemoveProviderApiKey = !isProviderSetupBusy && settingsState !== "saving" && providerReady;
  $: canReapplyRecordingShortcut = !isRecordingShortcutBusy && savedRecordingShortcut !== null;
  $: manualTranscriptionActionLabel =
    canRetryLocalSteps
      ? "Retry local save"
      : switchingProvider
        ? `Transcribe with ${selectedProvider?.label} instead`
        : selectedProvider && attemptedProvider
          ? `Retry transcription with ${selectedProvider.label}`
          : selectedProvider
            ? `Transcribe with ${selectedProvider.label}`
            : "Run transcription";
  $: recordingProviderMessage =
    settingsState === "loading" || providerSetupActionState === "checking"
      ? ""
      : selectedProvider
        ? providerReady
          ? ""
          : selectedProvider.setup === "localModel"
            ? "Install a Whisper model in"
            : `Add an API key for ${selectedProvider.label} in`
        : "Choose a transcription provider in";

  async function initializeWorkspace() {
    await Promise.all([
      settingsController.hydrateSettings().then(settingsController.refreshProviderReadiness),
      listTranscriptionProviders().then((providers) => {
        transcriptionProviders = providers;
      }).catch(() => {
        providerCatalogError = "SpeakEx could not load transcription providers.";
      }),
      settingsController.refreshRecordingShortcutStatus(false)
    ]);
    await recordingController.loadRecordingDevices();
    await recordingController.syncRecorderFromNative(true);

    if (activeRecordingSession === null && get(appStatus).phase === "idle") {
      syncIdleStatus();
    }
  }

  const settingsController = createSettingsController({
    getSettingsDraft: () => get(settingsDraft),
    patchSettingsDraft: (value) => {
      settingsDraft.patch(value);
    },
    setSettingsState: (state) => {
      settingsState = state;
    },
    setSettingsError: (message) => {
      settingsError = message;
    },
    getActiveRecordingSession: () => activeRecordingSession !== null,
    getAppStatusPhase: () => get(appStatus).phase,
    syncIdleStatus,
    getProviderApiKeyDraft: () => providerApiKeyDraft,
    setProviderApiKeyDraft: (value) => {
      providerApiKeyDraft = value;
    },
    getProviderReady: () => providerReady,
    setProviderReady: (value) => {
      providerReady = value;
    },
    setProviderReadinessState: (value) => {
      providerReadinessState = value;
    },
    setProviderSetupActionState: (value) => {
      providerSetupActionState = value;
    },
    getProviderSetupActionState: () => providerSetupActionState,
    setProviderSetupStatusDetail: (value) => {
      providerSetupStatusDetail = value;
    },
    setWhisperModelDownload: (value) => {
      whisperModelDownload = value;
    },
    getRecordingShortcutDraft: () => recordingShortcutDraft,
    setRecordingShortcutDraft: (value) => {
      recordingShortcutDraft = value;
    },
    setRecordingShortcutStatus: (value) => {
      recordingShortcutStatus = value;
    },
    getRecordingShortcutActionState: () => recordingShortcutActionState,
    setRecordingShortcutActionState: (value) => {
      recordingShortcutActionState = value;
    },
    setRecordingShortcutError: (value) => {
      recordingShortcutError = value;
    },
    canClearRecordingShortcut: () => canClearRecordingShortcut,
    reportErrorLog
  });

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

      if (get(activeSection) === "diagnostics") {
        await logsController.loadErrorLogs();
      }
    } catch {
      console.warn("SpeakEx could not save an error log.");
    }
  }

  function resetTranscriptionRun(options: { clearCompletedRecordingMetadata?: boolean } = {}) {
    latestTranscript = null;
    editedTranscriptText = "";
    latestManualTranscriptionResult = null;

    if (options.clearCompletedRecordingMetadata) {
      latestCompletedRecordingMetadata = null;
      completedTranscriptionStatus = null;
    }
  }

  onMount(() => {
    const shortcutStatusListener = listenForRecordingShortcutChanges((status) => {
      recordingShortcutStatus = status;
    }).catch(() => undefined);
    windowChrome = connectWindowChrome(
      (maximized) => { isWindowMaximized = maximized; },
      () => console.warn("SpeakEx could not update window controls.")
    );

    void initializeWorkspace();
    void historyController.loadHistoryEntries();

    return () => {
      windowChrome?.disconnect();
      void shortcutStatusListener.then((unlisten) => unlisten?.());
    };
  });

  onDestroy(() => {
    recordingController.stopRecordingDevicePolling();
    recordingController.stopRecordingStatusPolling();
  });

  function showSection(section: AppSection) {
    activeSection.set(section);

    if (section === "diagnostics") {
      void logsController.loadErrorLogs();
    }
  }

  function syncIdleStatus(detail?: string) {
    const input = resolveRecordingInput(availableRecordingDevices, get(settingsDraft).selectedMicrophone);
    appStatus.setStatus(
      buildIdleAppStatus({
        recordingDevicesState,
        recordingDevicesError,
        hasRecordingInput: input !== undefined,
        selectedMicrophoneLabel: input?.label ?? "No microphone",
        detail
      })
    );
  }

  function resolveSelectedDeviceName() {
    const selectedMicrophone = get(settingsDraft).selectedMicrophone;

    return selectedMicrophone === "default" ? null : selectedMicrophone;
  }

  function resolveRecordingLimitMs() {
    return (
      latestRecordingStatus?.maxDurationMs ??
      get(appStatus).recordingTiming?.maxDurationMs ??
      get(appStatus).recordedAudio?.maxDurationMs ??
      fallbackRecordingLimitMs
    );
  }

  const recordingController = createRecordingController({
    getAvailableRecordingDevices: () => availableRecordingDevices,
    setAvailableRecordingDevices: (devices) => {
      availableRecordingDevices = devices;
    },
    setRecordingDevicesState: (state) => {
      recordingDevicesState = state;
    },
    setRecordingDevicesError: (message) => {
      recordingDevicesError = message;
    },
    getActiveRecordingSession: () => activeRecordingSession,
    setActiveRecordingSession: (session) => {
      activeRecordingSession = session;
    },
    getAppStatusPhase: () => get(appStatus).phase,
    getRecordedAudio: () => get(appStatus).recordedAudio,
    setAppStatus: (status) => {
      appStatus.setStatus(status);
    },
    syncIdleStatus,
    getSelectedMicrophoneLabel: () => selectedMicrophoneLabel,
    getRecordingCommandState: () => recordingCommandState,
    setRecordingCommandState: (state) => {
      recordingCommandState = state;
    },
    getCanStartRecording: () => canStartRecording,
    getCanDiscardRecording: () => canDiscardRecording,
    getCanConfirmRecordingAndTranscribe: () => canConfirmRecordingAndTranscribe,
    getCanRunManualTranscription: () => canRunManualTranscription,
    getManualSubmission: () => manualSubmission,
    getReadyProvider: () => readyProvider,
    setCompletedTranscriptionStatus: (status) => {
      completedTranscriptionStatus = status;
    },
    resolveSelectedDeviceName,
    resolveRecordingLimitMs,
    setLatestRecordingStatus: (status) => {
      latestRecordingStatus = status;
    },
    resetTranscriptionRun,
    setLatestCompletedRecordingMetadata: (value) => {
      latestCompletedRecordingMetadata = value;
    },
    setLatestTranscript: (value) => {
      if (value === null) {
        editedTranscriptText = "";
      } else if (latestTranscript?.text !== value.text || latestTranscript?.provider !== value.provider ||
          latestTranscript?.model !== value.model) {
        editedTranscriptText = value.text;
      }
      latestTranscript = value;
    },
    setLatestManualTranscriptionResult: (value) => {
      latestManualTranscriptionResult = value;
    },
    setActiveTranscriptionCommand: (value) => {
      activeTranscriptionCommand = value;
    },
    getTranscribableRecordedAudio: () => transcribableRecordedAudio,
    getManualOutcomeSettingsSnapshot: () => {
      const currentSettings = get(settingsDraft);

      return {
        autoCopy: currentSettings.autoCopy,
        saveAudioFiles: currentSettings.saveAudioFiles,
        saveTranscriptionHistory: currentSettings.saveTranscriptionHistory
      };
    },
    loadHistoryEntries: historyController.loadHistoryEntries,
    formatDuration,
    formatFileName,
    hiddenManualNotificationCompletedMessage,
    hiddenManualNotificationFailedMessage,
    reportErrorLog
  });

</script>

<svelte:head>
  <title>SpeakEx — Local-first Transcription</title>
  <meta
    name="description"
    content="SpeakEx desktop app with local recording, selectable transcription providers, retry guidance, privacy-safe hidden-window notifications, history, and settings."
  />
</svelte:head>

<main class="app-shell">
  <header class="window-titlebar">
    <button
      class="window-drag-region"
      type="button"
      aria-label="Move window"
      on:mousedown={() => windowChrome?.startDragging()}
      on:dblclick={() => windowChrome?.toggleMaximize()}
    >
      <img class="window-icon" src="/app-icon.svg" alt="" />
      <span class="window-title">{defaultWindowTitle}</span>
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

  <Sidebar
    currentSection={$activeSection}
    onSelectSection={showSection}
  />

  <section class="workspace">
    {#if $activeSection === "recording"}
      <RecordingSection
        workflowError={$appStatus.phase === "error" ? $appStatus.transcriptPreview : ""}
        outcomeWarnings={latestManualTranscriptionResult ? collectOutcomeWarnings(latestManualTranscriptionResult) : []}
        recordingSession={activeRecordingSession}
        recordingStatus={latestRecordingStatus}
        recordingCommand={recordingCommandState}
        {isRunningTranscription}
        isRetryingLocal={canRetryLocalSteps}
        transcript={latestTranscript}
        bind:editedText={editedTranscriptText}
        {transcriptLanguage}
        {transcriptProviderLabel}
        recordedAudio={displayedRecordedAudio}
        canStartRecording={canStartRecording}
        canDiscardRecording={canDiscardRecording}
        canConfirmRecordingAndTranscribe={canConfirmRecordingAndTranscribe}
        hasTranscribableRecordedAudio={hasTranscribableRecordedAudio}
        canRunManualTranscription={canRunManualTranscription}
        {canRetryLocalSteps}
        manualTranscriptionActionLabel={manualTranscriptionActionLabel}
        transcriptionProviderOnStop={readyProvider?.label ?? null}
        microphoneLabel={selectedMicrophone?.label ?? ""}
        microphoneMessage={recordingDevicesState === "error"
          ? recordingDevicesError
          : recordingDevicesState === "ready" && !selectedMicrophone
            ? "Connect a microphone to start recording."
            : microphoneFallbackMessage}
        providerLabel={selectedProvider?.label ?? null}
        providerMessage={recordingProviderMessage}
        providerError={providerCatalogError}
        recordingShortcut={activeRecordingShortcut}
        onBeginRecording={recordingController.beginRecording}
        onDiscardRecording={recordingController.discardRecording}
        onConfirmRecordingAndTranscribe={recordingController.confirmRecordingAndTranscribe}
        onStartManualTranscription={recordingController.startManualTranscription}
        onOpenSettings={() => showSection("settings")}
      />
    {:else if $activeSection === "history"}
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
    {:else if $activeSection === "diagnostics"}
      <LogsSection
        {logsState}
        {logsError}
        {logsEntries}
        {isClearingLogs}
        onClearAllLogs={logsController.clearAllErrorLogs}
        onBack={() => showSection("settings")}
      />
    {:else if $activeSection === "settings"}
      <SettingsSection
        onOpenDiagnostics={() => showSection("diagnostics")}
        transcriptionProviders={transcriptionProviders}
        providerCatalogError={providerCatalogError}
        selectedProvider={selectedProvider}
        disableProviderSelection={settingsState === "loading" || isProviderSetupChanging}
        onUpdateProvider={settingsController.updateProvider}
        onUpdateOpenRouterModel={settingsController.updateOpenRouterModel}
        onUpdateWhisperModel={settingsController.updateWhisperModel}
        onInstallWhisperModel={settingsController.installSelectedWhisperModel}
        {whisperModelDownload}
        whisperModelStatusDetail={providerSetupStatusDetail}
        whisperModelChecking={providerSetupActionState === "checking"}
        bind:providerApiKeyDraft
        bind:recordingShortcutDraft
        settingsDraft={$settingsDraft}
        selectedMicrophoneValue={selectedMicrophone?.name ?? ""}
        {recordingInputOptions}
        languageOptions={settingsLanguageOptions}
        {selectedLanguage}
        {providerReady}
        providerApiKeyStatusMessage={providerApiKeyStatusMessage}
        settingsStatusMessage={settingsStatusMessage}
        recordingDevicesStatusMessage={recordingDevicesStatusMessage}
        isProviderSetupBusy={isProviderSetupBusy || settingsState === "saving"}
        providerApiKeyPrimaryActionLabel={providerApiKeyPrimaryActionLabel}
        canRemoveProviderApiKey={canRemoveProviderApiKey}
        recordingShortcutStatusMessage={recordingShortcutStatusMessage}
        {usesDesktopShortcutSetup}
        canTestRecordingShortcut={activeRecordingShortcut !== null && !isRecordingShortcutBusy &&
          activeRecordingSession === null && !isRunningTranscription}
        isRecordingShortcutBusy={isRecordingShortcutBusy}
        recordingShortcutPrimaryActionLabel={recordingShortcutPrimaryActionLabel}
        canSubmitRecordingShortcut={canSubmitRecordingShortcut}
        canReapplyRecordingShortcut={canReapplyRecordingShortcut}
        canClearRecordingShortcut={canClearRecordingShortcut}
        onSubmitProviderApiKey={settingsController.submitProviderApiKey}
        onRemoveProviderApiKey={settingsController.removeProviderApiKey}
        onUpdateMicrophone={settingsController.updateMicrophone}
        onUpdateLanguage={settingsController.updateLanguage}
        onToggleSetting={settingsController.toggleSetting}
        onSubmitRecordingShortcut={() => settingsController.submitRecordingShortcut(suggestedRecordingShortcut)}
        onReapplyRecordingShortcut={settingsController.reapplySavedRecordingShortcut}
        onClearRecordingShortcut={settingsController.clearRecordingShortcutSetting}
      />
    {/if}
  </section>
</main>

<style>
  :global(.app-root) {
    display: contents;
  }

  :global(body) {
    --ink: #f0f1f6;
    --muted: #b8bece;
    --accent: #bbc5ff;
    --line: #343845;
    --surface: #242730;
    margin: 0;
    min-width: 320px;
    min-height: 100vh;
    font-family:
      Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    color-scheme: dark;
    background: #1c1e25;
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
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .app-shell {
    height: 100vh;
    display: grid;
    grid-template-columns: 190px minmax(0, 1fr);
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
    background: #17191f;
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
    color: #f3f3f5;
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
    color: #d5d5d9;
    cursor: default;
    transition:
      background-color 140ms ease,
      color 140ms ease;
  }

  .window-control:hover {
    background: rgba(255, 255, 255, 0.08);
    color: #ffffff;
  }

  .window-control-close:hover {
    background: #d63b3b;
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
    background: #17191f;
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
    background: #1c1e25;
  }

  :global(.sidebar) {
    min-height: 0;
  }

  @media (max-width: 650px) {
    .app-shell {
      grid-template-columns: 1fr;
      grid-template-rows: 44px auto minmax(0, 1fr);
    }
  }
</style>
