<script lang="ts">
  import { afterNavigate } from "$app/navigation";
  import { tick } from "svelte";
  import { get } from "svelte/store";
  import NavigationIcon from "$lib/components/ui/NavigationIcon.svelte";
  import ShortcutKeys from "$lib/components/ui/ShortcutKeys.svelte";
  import type { OnboardingProgress, OnboardingStep } from "$lib/features/onboarding/progress";
  import type { RecorderWorkspace } from "$lib/features/recording/workspace";
  import type { SettingsWorkspace } from "$lib/features/settings/workspace";
  import { getRecordingShortcutDisplayTokens } from "$lib/features/shortcut/presenter";
  import type { ProviderId } from "$lib/settings/schema";
  import MicrophoneStep from "./MicrophoneStep.svelte";
  import ShortcutStep from "./ShortcutStep.svelte";
  import TranscriptionStep from "./TranscriptionStep.svelte";
  import { motionEnabled, standardEase } from "./motion";
  import "./onboarding.css";

  export let progress: OnboardingProgress;
  export let settings: SettingsWorkspace;
  export let recorder: RecorderWorkspace;
  export let onProgress: (progress: OnboardingProgress) => void;
  export let onExit: (exit: "deferred" | "completed") => void;

  const steps = [
    { title: "Choose how to transcribe", description: "Run Whisper on this device or connect a cloud provider.", icon: "transcription" },
    { title: "Let’s hear your voice", description: "Choose a microphone and try your first recording.", icon: "recording" },
    { title: "Your voice, anywhere", description: "Start and stop dictation from any app with a global shortcut.", icon: "shortcuts" },
    { title: "", description: "", icon: null }
  ] as const;
  const settingsView = settings.view;
  const recorderView = recorder.view;

  let step = progress.step;
  let restoring = step > 0;
  let direction = 1;
  let showMotion = false;
  let transitioning = false;
  let closed = false;
  let working = false;
  let shortcutBusy = false;
  let lastCloud: ProviderId | null = null;
  let flow: HTMLElement;

  $: setup = $settingsView.recorderSetup;
  $: if ($settingsView.selectedProvider?.setup === "apiKey") lastCloud = $settingsView.selectedProvider.id;
  $: providerReady = setup.kind === "ready";
  $: current = steps[step];
  $: recording = $recorderView.props;
  $: readyToRecord = providerReady && Boolean(recording.microphoneLabel);
  $: heading = current.title || (readyToRecord ? "You’re ready to speak"
    : providerReady ? "Transcription is set up" : "Finish transcription setup");
  $: description = current.description || (providerReady
    ? !readyToRecord ? "Connect a microphone when you’re ready to record."
    : progress.hasTranscript ? "Your first transcript is ready. Keep recording in SpeakeX." : "Start a recording whenever you’re ready."
    : "Choose a provider and make sure it’s ready before starting a recording.");
  $: summaryModel = setup.kind === "ready" ? setup.modelLabel ?? $settingsView.selectedProvider?.defaultModel : null;
  $: recordingBusy = !!(recording.recordingCommand || recording.recordingSession || recording.isRunningTranscription);
  $: stageBusy = (step === 1 && recordingBusy) || (step === 2 && shortcutBusy);
  $: canTest = $settingsView.activeRecordingShortcut !== null &&
    !$settingsView.props.isRecordingShortcutBusy && $recorderView.recorderIdle;
  $: testDone = progress.hasTranscript || Boolean(recording.transcript?.text.trim());
  $: shortcutTokens = getRecordingShortcutDisplayTokens($settingsView.activeRecordingShortcut);
  $: shouldSaveKey = $settingsView.selectedProvider?.setup === "apiKey" &&
    $settingsView.props.providerApiKeyDraft.trim().length > 0;
  $: primaryLabel = step === 0 ? transcriptionActionLabel(setup, shouldSaveKey, working)
    : step === 3 ? providerReady ? "Get started" : "Review setup"
    : "Continue";
  $: disablePrimary = restoring || transitioning || working || stageBusy ||
    (step === 0 && !canAdvanceTranscription(setup, shouldSaveKey)) ||
    (step === 1 && (!providerReady || !testDone)) ||
    (step === 2 && shortcutTokens.length === 0);
  $: if (restoring && !$settingsView.isLoading && !$settingsView.providerCatalogLoading &&
    (setup.kind !== "checking" || $settingsView.props.providerCatalogError)) {
    restoring = false;
    if (!providerReady) {
      step = 0;
      onProgress({ ...progress, step: 0 });
    }
    void focusHeading();
  }

  function transcriptionActionLabel(
    selectedSetup: typeof setup,
    saveKey: boolean,
    pending: boolean
  ) {
    switch (selectedSetup.kind) {
      case "install": return selectedSetup.error ? "Retry & continue" : "Install & continue";
      case "installing": return selectedSetup.percent >= 100 ? "Verifying model…" : "Downloading…";
      case "configure": return saveKey ? "Save key & continue" : "Continue";
      case "ready": return saveKey ? "Replace key & continue" : "Continue";
      case "checking": return pending ? "Saving…" : "Continue";
      default: return "Continue";
    }
  }

  function canAdvanceTranscription(selectedSetup: typeof setup, saveKey: boolean) {
    return selectedSetup.kind === "ready" || selectedSetup.kind === "install" ||
      (selectedSetup.kind === "configure" && saveKey);
  }

  async function focusHeading() {
    await tick();
    flow?.querySelector<HTMLElement>(`[data-step="${step}"] h1`)?.focus({ preventScroll: true });
  }

  function setStep(next: OnboardingStep) {
    if (closed || step === next || transitioning || stageBusy) return;
    const old = flow.querySelector<HTMLElement>(`[data-step="${step}"]`);
    if (old) {
      old.inert = true;
      old.setAttribute("aria-hidden", "true");
    }
    direction = next > step ? 1 : -1;
    showMotion = motionEnabled();
    transitioning = true;
    step = next;
    onProgress({ ...progress, step });
    void focusHeading();
    if (!showMotion) void tick().then(() => { transitioning = false; });
  }

  async function advance() {
    if (closed || working || transitioning || disablePrimary) return;

    if (step === 0) {
      working = true;
      try {
        if (setup.kind === "install") {
          await settings.actions.onInstallWhisperModel(setup.modelId, setup.sizeBytes);
        } else if (shouldSaveKey) {
          await settings.actions.onSubmitProviderApiKey();
          if (get(settingsView).props.providerApiKeyDraft.trim()) return;
        }
        if (get(settingsView).recorderSetup.kind === "ready") setStep(1);
      } finally {
        working = false;
      }
    } else if (step === 3) {
      if (providerReady) exit("completed");
      else setStep(0);
    } else {
      setStep(step === 1 ? 2 : 3);
    }
  }

  function skip() {
    if (transitioning || stageBusy || working) return;
    if (step === 1 && providerReady) setStep(2);
    else if (step === 2) setStep(3);
  }

  function reportTestCompleted() {
    if (!progress.hasTranscript) onProgress({ ...progress, hasTranscript: true });
  }

  function exit(outcome: "deferred" | "completed") {
    if (closed || stageBusy || transitioning) return;
    closed = true;
    settings.actions.onEditProviderApiKey("");
    onExit(outcome);
  }

  function enterStep(_node: Element) {
    const offset = direction * 32;
    return {
      duration: showMotion ? 285 : 0, easing: standardEase,
      css: (t: number) => `opacity: ${t}; transform: translateX(${(1 - t) * offset}px)`
    };
  }

  function leaveStep(_node: Element) {
    const offset = -direction * 32;
    return {
      duration: showMotion ? 215 : 0, easing: standardEase,
      css: (t: number) => `opacity: ${t}; transform: translateX(${(1 - t) * offset}px)`
    };
  }

  function fadeOut(_node: Element) {
    return { duration: motionEnabled() ? 145 : 0, css: (t: number) => `opacity: ${t}` };
  }
  afterNavigate(() => {
    if (!restoring && document.activeElement === document.body) void focusHeading();
  });
</script>

<section class="onboarding" aria-label="First steps" bind:this={flow} out:fadeOut>
  <header class="onboarding-header">
    <span class="flow-label">First steps</span>
    <span class="step-count">
      <span class="sr-only">{step === 3 ? "Setup summary" : `Step ${step + 1} of 3`}</span>
      <span aria-hidden="true">{step === 3 ? "Summary" : `0${step + 1} / 03`}</span>
    </span>
    <button type="button" class="ob-button quiet defer" disabled={stageBusy || transitioning}
      onclick={() => exit("deferred")}>Set up later</button>
  </header>

  <div class="stage">
    {#if restoring}
      <div class="restore-status" role="status">Checking your setup…</div>
    {:else}
      {#key step}
        <div class="step-layer" data-step={step} in:enterStep out:leaveStep
          onintroend={() => { transitioning = false; }}>
          <div class="step-center">
            <div class="step-content" class:completion={step === 3}>
              <div class="step-heading">
                <div class="step-icon" class:success={step === 3 && readyToRecord} aria-hidden="true">
                  {#if current.icon}
                    <NavigationIcon name={current.icon} selected={false} size={27} />
                  {:else if readyToRecord}
                    <svg width="27" height="27" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                      <path class="check-stroke" pathLength="1" d="m5 12 4.1 4.1L19 6.5" />
                    </svg>
                  {:else}
                    <NavigationIcon name="transcription" selected={false} size={27} />
                  {/if}
                </div>
                <h1 tabindex="-1">{heading}</h1>
                <p>{description}</p>
              </div>

              <div class="step-controls">
                {#if step === 0}
                  <TranscriptionStep {settings} {lastCloud} />
                {:else if step === 1}
                  <MicrophoneStep {settings} {recorder} onTestCompleted={reportTestCompleted} />
                {:else if step === 2}
                  <ShortcutStep {settings} {canTest} onBusyChange={(busy) => { shortcutBusy = busy; }} />
                {:else}
                  <dl class="setup-summary">
                    <div>
                      <dt>Transcription</dt>
                      <dd>{#if providerReady}
                          {$settingsView.selectedProvider?.label}{summaryModel && summaryModel !== $settingsView.selectedProvider?.label
                            ? ` · ${summaryModel}` : ""}
                        {:else}Setup needed{/if}</dd>
                    </div>
                    <div><dt>Microphone</dt><dd>{recording.microphoneLabel || "No input available"}</dd></div>
                    <div><dt>Test recording</dt><dd>{testDone ? "Transcribed" : "Skipped"}</dd></div>
                    <div>
                      <dt>Global shortcut</dt>
                      <dd>{#if shortcutTokens.length}
                          <ShortcutKeys tokens={shortcutTokens} />
                        {:else}Not enabled{/if}</dd>
                    </div>
                  </dl>
                {/if}
              </div>
            </div>
          </div>
        </div>
      {/key}
    {/if}
  </div>

  <footer class="onboarding-footer">
    <button type="button" class="ob-button quiet back" disabled={step === 0 || restoring || stageBusy || transitioning || working}
      onclick={() => setStep(step === 1 ? 0 : step === 2 ? 1 : 2)}>
      <svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m14 6-6 6 6 6"/></svg>
      Back
    </button>
    <div class="pagination" aria-hidden="true">
      {#each [0, 1, 2] as index (index)}
        <span class:current={index === Math.min(step, 2)} class:passed={index < step}></span>
      {/each}
    </div>
    <div class="forward">
      {#if (step === 1 && !testDone) || step === 2}
        <button type="button" class="ob-button quiet" disabled={transitioning || stageBusy || (step === 1 && !providerReady)}
          onclick={skip}>{step === 1 ? "Skip test" : "Skip"}</button>
      {/if}
      <button type="button" class="ob-button primary advance" disabled={disablePrimary} onclick={advance}>
        {primaryLabel}
        <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14m-6-6 6 6-6 6"/></svg>
      </button>
    </div>
  </footer>
</section>
