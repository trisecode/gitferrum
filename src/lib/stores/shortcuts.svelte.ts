import { DEFAULT_SHORTCUTS, SHORTCUT_IDS, findAction, formatCombo, type ShortcutId } from "$lib/utils/keymap";

const KEY = "gitferrum-shortcuts";

function savedOverrides(): Partial<Record<ShortcutId, string>> {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    const out: Partial<Record<ShortcutId, string>> = {};
    for (const id of SHORTCUT_IDS) if (typeof raw[id] === "string") out[id] = raw[id];
    return out;
  } catch {
    return {};
  }
}

class ShortcutsStore {
  /** Changes from the defaults ("" = no shortcut). */
  overrides = $state<Partial<Record<ShortcutId, string>>>(savedOverrides());
  /** A shortcut is being recorded in Settings: global shortcuts are off. */
  recording = $state(false);

  bindings = $derived.by(() => {
    const out = { ...DEFAULT_SHORTCUTS };
    for (const id of SHORTCUT_IDS) if (id in this.overrides) out[id] = this.overrides[id]!;
    return out;
  });

  get(id: ShortcutId): string {
    return this.bindings[id];
  }

  /** Display form of an action's shortcut ("" when it has none). */
  label(id: ShortcutId): string {
    return formatCombo(this.bindings[id]);
  }

  /** Action already using `combo`, other than `except`. */
  conflict(combo: string, except: ShortcutId): ShortcutId | null {
    const others = { ...this.bindings, [except]: "" };
    return combo ? findAction(others, combo) : null;
  }

  /** Bind `combo` to `id`; an action that had it loses it. Returns that action. */
  set(id: ShortcutId, combo: string): ShortcutId | null {
    const taken = this.conflict(combo, id);
    const next = { ...this.overrides, [id]: combo };
    if (taken) next[taken] = "";
    this.save(next);
    return taken;
  }

  reset(id: ShortcutId) {
    const next = { ...this.overrides };
    delete next[id];
    // Getting its default back may take it from another action.
    const taken = this.conflict(DEFAULT_SHORTCUTS[id], id);
    if (taken) next[taken] = "";
    this.save(next);
  }

  resetAll() {
    this.save({});
  }

  match(combo: string): ShortcutId | null {
    return findAction(this.bindings, combo);
  }

  private save(next: Partial<Record<ShortcutId, string>>) {
    // Drop entries equal to the default.
    for (const id of SHORTCUT_IDS) if (next[id] === DEFAULT_SHORTCUTS[id]) delete next[id];
    this.overrides = next;
    localStorage.setItem(KEY, JSON.stringify(next));
  }
}

export const shortcutsStore = new ShortcutsStore();
