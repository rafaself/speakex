import { describe, expect, it } from "vitest";

import {
  captureShortcutFromKeyboardEvent,
  formatRecordingShortcutForText,
  getRecordingShortcutDisplayTokens
} from "./presenter";

const baseKeyboardEvent = {
  key: "",
  code: "",
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false
};

describe("shortcut presenter", () => {
  it("captures primary modifier shortcuts with a letter key", () => {
    expect(
      captureShortcutFromKeyboardEvent({
        ...baseKeyboardEvent,
        key: "a",
        code: "KeyA",
        ctrlKey: true,
        altKey: true
      })
    ).toEqual({
      kind: "shortcut",
      value: "CommandOrControl+Alt+A"
    });
  });

  it("allows function keys without modifiers", () => {
    expect(
      captureShortcutFromKeyboardEvent({
        ...baseKeyboardEvent,
        key: "F8",
        code: "F8"
      })
    ).toEqual({
      kind: "shortcut",
      value: "F8"
    });
  });

  it("distinguishes physical Control, Command, and Windows keys", () => {
    const key = { ...baseKeyboardEvent, key: "a", code: "KeyA" };
    expect(captureShortcutFromKeyboardEvent({ ...key, ctrlKey: true }, "MacIntel"))
      .toEqual({ kind: "shortcut", value: "Ctrl+A" });
    expect(captureShortcutFromKeyboardEvent({ ...key, metaKey: true }, "MacIntel"))
      .toEqual({ kind: "shortcut", value: "CommandOrControl+A" });
    expect(captureShortcutFromKeyboardEvent({ ...key, ctrlKey: true, metaKey: true }, "Win32"))
      .toEqual({ kind: "shortcut", value: "Ctrl+Super+A" });
    expect(getRecordingShortcutDisplayTokens("Ctrl+Super+A", "Win32")).toEqual(["Ctrl", "Win", "A"]);
    expect(captureShortcutFromKeyboardEvent({ ...key, key: "F25", code: "F25" }).kind).toBe("invalid");
  });

  it("asks for one more key when only modifiers are pressed", () => {
    expect(
      captureShortcutFromKeyboardEvent({
        ...baseKeyboardEvent,
        key: "Shift",
        code: "ShiftLeft",
        shiftKey: true
      })
    ).toEqual({
      kind: "incomplete",
      message: "Add one more key to finish the shortcut."
    });
  });

  it("requires modifiers for regular typing keys", () => {
    expect(
      captureShortcutFromKeyboardEvent({
        ...baseKeyboardEvent,
        key: "a",
        code: "KeyA"
      })
    ).toEqual({
      kind: "incomplete",
      message: "Add Ctrl/Cmd, Alt, or Shift so the shortcut does not conflict with normal typing."
    });
  });

  it("formats stored shortcuts for the current platform", () => {
    expect(getRecordingShortcutDisplayTokens("CommandOrControl+Alt+A", "Linux x86_64")).toEqual([
      "Ctrl",
      "Alt",
      "A"
    ]);
    expect(formatRecordingShortcutForText("CommandOrControl+Alt+A", "MacIntel")).toBe(
      "Cmd + Option + A"
    );
    expect(formatRecordingShortcutForText("control+alt+KeyA", "Linux x86_64")).toBe("Ctrl + Alt + A");
    expect(formatRecordingShortcutForText("super+shift+Digit2", "MacIntel")).toBe("Cmd + Shift + 2");
  });
});
