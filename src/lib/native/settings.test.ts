import { invoke } from "@tauri-apps/api/core";
import { expect, it, vi } from "vitest";
import { createDefaultAppSettings } from "$lib/settings/schema";
import { loadAppSettings, saveAppSettings } from "./settings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

it("loads saved preferences and fills defaults without writing settings", async () => {
  vi.mocked(invoke).mockResolvedValue({
    transcription_provider: null,
    auto_copy: false,
    whisper_language: "ja"
  });

  await expect(loadAppSettings()).resolves.toEqual({
    ...createDefaultAppSettings(),
    autoCopy: false,
    whisperLanguage: "ja"
  });
  expect(invoke).toHaveBeenCalledExactlyOnceWith("load_app_settings");
});

it("saves the chosen duration in minutes and restores it", async () => {
  vi.mocked(invoke).mockClear().mockResolvedValue(undefined);
  const settings = { ...createDefaultAppSettings(), recordingLimitMinutes: 60 as const };
  await expect(saveAppSettings(settings)).resolves.toEqual(settings);
  expect(invoke).toHaveBeenCalledWith("save_app_settings", {
    settings: expect.objectContaining({ recording_limit_minutes: 60 })
  });

  vi.mocked(invoke).mockResolvedValue({ recording_limit_minutes: 60 });
  await expect(loadAppSettings()).resolves.toMatchObject({ recordingLimitMinutes: 60 });
  vi.mocked(invoke).mockResolvedValue({ recording_limit_minutes: 90 });
  await expect(loadAppSettings()).resolves.toMatchObject({ recordingLimitMinutes: 15 });
});
