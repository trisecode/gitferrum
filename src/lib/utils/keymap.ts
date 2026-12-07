/**
 * Keyboard shortcuts as strings like "Mod+Shift+P": modifiers in a fixed
 * order (Mod, Ctrl, Alt, Shift), then the key. "Mod" is Cmd on macOS and
 * Ctrl elsewhere; "Ctrl" is the Control key itself (only distinct on macOS).
 */

export const SHORTCUT_IDS = [
  "palette",
  "openRepo",
  "commit",
  "search",
  "undo",
  "redo",
  "fetch",
  "pull",
  "push",
  "newBranch",
  "toggleSidebar",
  "toggleTerminal",
  "showChanges",
  "filter",
  "settings",
  "openFile",
  "launchpad",
] as const;

export type ShortcutId = (typeof SHORTCUT_IDS)[number];

export const DEFAULT_SHORTCUTS: Record<ShortcutId, string> = {
  palette: "Mod+K",
  openRepo: "Mod+O",
  commit: "Mod+Enter",
  search: "Mod+F",
  undo: "Mod+Z",
  redo: "Mod+Shift+Z",
  fetch: "Mod+Shift+F",
  pull: "Mod+Shift+L",
  // Publishing is deliberate: no shortcut until the user picks one.
  push: "",
  newBranch: "Mod+Shift+B",
  toggleSidebar: "Mod+B",
  toggleTerminal: "Ctrl+`",
  showChanges: "Mod+Shift+C",
  filter: "Mod+Shift+G",
  settings: "Mod+,",
  openFile: "Mod+P",
  launchpad: "Mod+Shift+K",
};

export const isMac = (): boolean =>
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

/** Punctuation by physical key, so Shift does not change it ("Shift+," not "<"). */
const CODE_KEYS: Record<string, string> = {
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Space: "Space",
};

const MODIFIER_KEYS = new Set(["Meta", "Control", "Alt", "Shift", "CapsLock", "Fn", "OS", "Hyper", "Super", "AltGraph"]);

type KeyLike = Pick<KeyboardEvent, "key" | "code" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">;

/** The shortcut a key press makes, or null for a lone modifier. */
export function comboFromEvent(e: KeyLike, mac = isMac()): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;
  let key: string;
  if (/^Key[A-Z]$/.test(e.code) && !/^[a-z]$/i.test(e.key)) {
    // Option+letter on macOS types a symbol: name the letter.
    key = e.code.slice(3);
  } else if (/^[a-z]$/i.test(e.key)) {
    key = e.key.toUpperCase();
  } else if (/^Digit[0-9]$/.test(e.code)) {
    key = e.code.slice(5);
  } else if (e.code in CODE_KEYS) {
    key = CODE_KEYS[e.code];
  } else if (e.key === " ") {
    key = "Space";
  } else {
    key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  }
  const mods: string[] = [];
  if (mac ? e.metaKey : e.ctrlKey) mods.push("Mod");
  if (mac && e.ctrlKey) mods.push("Ctrl");
  if (!mac && e.metaKey) mods.push("Meta");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  return [...mods, key].join("+");
}

/** A shortcut as this platform matches it: off macOS, Ctrl is Mod. */
export function normalize(combo: string, mac = isMac()): string {
  if (!combo) return "";
  const parts = combo.split("+");
  const key = parts.pop() ?? "";
  const mods = new Set(parts.map((m) => (!mac && m === "Ctrl" ? "Mod" : m)));
  const order = ["Mod", "Ctrl", "Meta", "Alt", "Shift"];
  return [...order.filter((m) => mods.has(m)), key].join("+");
}

/** Whether the shortcut uses a modifier that keeps it out of typed text. */
export function hasCommandModifier(combo: string): boolean {
  return /(^|\+)(Mod|Ctrl|Meta|Alt)\+/.test(combo);
}

const MAC_SYMBOLS: Record<string, string> = {
  Mod: "⌘",
  Ctrl: "⌃",
  Alt: "⌥",
  Shift: "⇧",
  Enter: "↵",
  Escape: "⎋",
  Backspace: "⌫",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
};

/** How a shortcut is shown: "⇧⌘P" on macOS, "Ctrl+Shift+P" elsewhere. */
export function formatCombo(combo: string, mac = isMac()): string {
  if (!combo) return "";
  const parts = normalize(combo, mac).split("+");
  if (mac) return parts.map((p) => MAC_SYMBOLS[p] ?? p).join("");
  return parts.map((p) => (p === "Mod" ? "Ctrl" : p)).join("+");
}

/** The action bound to `combo` in `bindings`, if any. */
export function findAction(bindings: Record<ShortcutId, string>, combo: string, mac = isMac()): ShortcutId | null {
  const want = normalize(combo, mac);
  for (const id of SHORTCUT_IDS) {
    if (bindings[id] && normalize(bindings[id], mac) === want) return id;
  }
  return null;
}
