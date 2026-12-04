import { describe, it, expect } from "vitest";
import { comboFromEvent, normalize, formatCombo, findAction, hasCommandModifier, DEFAULT_SHORTCUTS } from "$lib/utils/keymap";

const ev = (key: string, code: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}) => ({
  key,
  code,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe("comboFromEvent", () => {
  it("uses Mod for Cmd on macOS and Ctrl elsewhere", () => {
    expect(comboFromEvent(ev("k", "KeyK", { metaKey: true }), true)).toBe("Mod+K");
    expect(comboFromEvent(ev("k", "KeyK", { ctrlKey: true }), false)).toBe("Mod+K");
    expect(comboFromEvent(ev("k", "KeyK", { ctrlKey: true }), true)).toBe("Ctrl+K");
  });

  it("orders modifiers and names shifted punctuation by key", () => {
    expect(comboFromEvent(ev("Z", "KeyZ", { metaKey: true, shiftKey: true }), true)).toBe("Mod+Shift+Z");
    expect(comboFromEvent(ev("<", "Comma", { metaKey: true, shiftKey: true }), true)).toBe("Mod+Shift+,");
    expect(comboFromEvent(ev("`", "Backquote", { ctrlKey: true }), true)).toBe("Ctrl+`");
  });

  it("names the letter when Option types a symbol", () => {
    expect(comboFromEvent(ev("ß", "KeyS", { altKey: true, metaKey: true }), true)).toBe("Mod+Alt+S");
  });

  it("ignores a lone modifier and names special keys", () => {
    expect(comboFromEvent(ev("Shift", "ShiftLeft", { shiftKey: true }), true)).toBeNull();
    expect(comboFromEvent(ev("Enter", "Enter", { metaKey: true }), true)).toBe("Mod+Enter");
    expect(comboFromEvent(ev("F5", "F5"), true)).toBe("F5");
  });
});

describe("normalize / format", () => {
  it("treats Ctrl as Mod off macOS", () => {
    expect(normalize("Ctrl+`", false)).toBe("Mod+`");
    expect(normalize("Ctrl+`", true)).toBe("Ctrl+`");
    expect(normalize("Shift+Mod+P", true)).toBe("Mod+Shift+P");
  });

  it("formats per platform", () => {
    expect(formatCombo("Mod+Shift+P", true)).toBe("⌘⇧P");
    expect(formatCombo("Mod+Shift+P", false)).toBe("Ctrl+Shift+P");
    expect(formatCombo("Mod+Enter", true)).toBe("⌘↵");
    expect(formatCombo("", true)).toBe("");
  });

  it("knows which shortcuts cannot be typed text", () => {
    expect(hasCommandModifier("Mod+K")).toBe(true);
    expect(hasCommandModifier("Shift+K")).toBe(false);
    expect(hasCommandModifier("F5")).toBe(false);
  });
});

describe("findAction", () => {
  it("finds the default bindings", () => {
    expect(findAction(DEFAULT_SHORTCUTS, "Mod+K", true)).toBe("palette");
    expect(findAction(DEFAULT_SHORTCUTS, "Mod+Shift+Z", true)).toBe("redo");
    expect(findAction(DEFAULT_SHORTCUTS, "Mod+`", false)).toBe("toggleTerminal");
    expect(findAction(DEFAULT_SHORTCUTS, "Mod+Shift+P", true)).toBeNull();
  });

  it("has no duplicate defaults", () => {
    const used = Object.values(DEFAULT_SHORTCUTS).filter(Boolean).map((c) => normalize(c, false));
    expect(new Set(used).size).toBe(used.length);
  });
});
