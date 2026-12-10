import { describe, expect, it } from "vitest";

import {
  createHistoryPreview,
  formatCreatedAt,
  mapHistoryEntry
} from "./presenters";

describe("history presenters", () => {
  it("builds a fallback preview for empty transcripts", () => {
    expect(createHistoryPreview("   ")).toBe("Untitled transcript");
  });

  it("bounds previews without splitting surrogate pairs", () => {
    expect(createHistoryPreview("🎙".repeat(181))).toBe(`${"🎙".repeat(179)}…`);
  });

  it("normalizes whitespace when building previews", () => {
    expect(createHistoryPreview("Hello   world\n\nfrom   SpeakeX")).toBe("Hello world from SpeakeX");
  });

  it("returns the original value when the created-at date is invalid", () => {
    expect(formatCreatedAt("not-a-date")).toBe("not-a-date");
  });

  it("maps a history summary into the UI view model", () => {
    expect(
      mapHistoryEntry({
        id: "entry-1",
        text: "First line\nSecond line",
        provider: "Gemini",
        model: "1.5-pro",
        language: null,
        durationMs: 65_000,
        copiedToClipboard: false,
        hasAudioFile: true,
        hasError: true,
        createdAt: "2026-04-28T12:00:00.000Z"
      })
    ).toMatchObject({
      id: "entry-1",
      text: "First line\nSecond line",
      preview: "First line Second line",
      createdAt: "2026-04-28T12:00:00.000Z",
      providerLabel: "Gemini · 1.5-pro",
      durationLabel: "01:05",
      languageLabel: "Auto / unspecified",
      clipboardLabel: "Not copied to clipboard",
      audioLabel: "Audio retained",
      hasAudio: true
    });
  });
});
