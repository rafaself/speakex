import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type RecordingShortcutState =
  "unconfigured" | "setupRequired" | "registering" | "active" | "invalid" | "unavailable";

export type RecordingShortcutSource = "none" | "saved" | "default" | "custom";

export interface RecordingShortcutStatus {
  backend?: "native" | "waylandPortal";
  state: RecordingShortcutState;
  source: RecordingShortcutSource;
  requestedShortcut: string | null;
  activeShortcut: string | null;
  detail: string | null;
}

export function listenForRecordingShortcutChanges(onChange: (status: RecordingShortcutStatus) => void) {
  return listen<RecordingShortcutStatus>("recording-shortcut-changed", (event) => onChange(event.payload));
}

export type ShortcutTestResult = "received" | "timedOut" | "cancelled";

export function testRecordingShortcut(onResult: (result: ShortcutTestResult) => void): Promise<void> {
  const result = new Channel<ShortcutTestResult>(onResult);
  return invoke<void>("test_recording_shortcut", { result });
}

export function cancelRecordingShortcutTest(): Promise<void> {
  return invoke<void>("cancel_recording_shortcut_test");
}

export function setRecordingShortcutCaptureActive(active: boolean): Promise<void> {
  return invoke<void>("set_recording_shortcut_capture_active", { active });
}

export async function getRecordingShortcutStatus(): Promise<RecordingShortcutStatus> {
  return invoke<RecordingShortcutStatus>("get_recording_shortcut_status");
}

export async function applyRecordingShortcut(
  shortcut: string | null
): Promise<RecordingShortcutStatus> {
  return invoke<RecordingShortcutStatus>("apply_recording_shortcut", { shortcut });
}
