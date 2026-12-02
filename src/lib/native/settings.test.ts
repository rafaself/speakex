import { invoke } from "@tauri-apps/api/core";
import { expect, it, vi } from "vitest";
import { createDefaultAppSettings } from "$lib/settings/schema";
import { loadAppSettings } from "./settings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

it("loads saved preferences and fills defaults without writing settings", async () => {
  vi.mocked(invoke).mockResolvedValue({
    transcription_provider: null,
    auto_copy: false,
    whisper_language: "ja"
  });

  await expect(loadAppSettings()).resolves.toEqual({
    ...createDefaultAppSettings(),
    provider: null,
    autoCopy: false,
    whisperLanguage: "ja"
  });
  expect(invoke).toHaveBeenCalledExactlyOnceWith("load_app_settings");
});
