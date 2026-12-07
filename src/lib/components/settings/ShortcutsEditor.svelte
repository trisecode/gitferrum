<script lang="ts">
  import { shortcutsStore } from "$lib/stores/shortcuts.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { SHORTCUT_IDS, DEFAULT_SHORTCUTS, comboFromEvent, formatCombo, type ShortcutId } from "$lib/utils/keymap";
  import { RotateCcw } from "lucide-svelte";

  let editing = $state<ShortcutId | null>(null);

  function name(id: ShortcutId): string {
    const t = i18n.t;
    const names: Record<ShortcutId, string> = {
      palette: t.commandPalette,
      openRepo: t.openRepository,
      commit: t.paletteCommit,
      search: t.searchCommits,
      undo: t.scUndo,
      redo: t.scRedo,
      fetch: t.fetch,
      pull: t.pull,
      push: t.push,
      newBranch: t.createBranchTitle,
      toggleSidebar: t.paletteToggleSidebar,
      toggleTerminal: t.paletteToggleTerminal,
      showChanges: t.paletteShowChanges,
      filter: t.filterGraph,
      settings: t.settings,
      openFile: t.scOpenFile,
      launchpad: t.launchpad,
    };
    return names[id];
  }

  function start(id: ShortcutId) {
    editing = id;
    shortcutsStore.recording = true;
  }

  function stop() {
    editing = null;
    shortcutsStore.recording = false;
  }

  /** While recording: the next key press becomes the shortcut. */
  function onKeydown(e: KeyboardEvent) {
    if (!editing) return;
    e.preventDefault();
    e.stopPropagation();
    const plain = !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey;
    if (plain && e.key === "Escape") return stop();
    const id = editing;
    if (plain && (e.key === "Backspace" || e.key === "Delete")) {
      shortcutsStore.set(id, "");
      return stop();
    }
    const combo = comboFromEvent(e);
    if (!combo) return; // only a modifier so far
    const taken = shortcutsStore.set(id, combo);
    if (taken) toastStore.show(i18n.t.shortcutMoved(formatCombo(combo), name(taken)));
    stop();
  }

  $effect(() => () => (shortcutsStore.recording = false));
</script>

<svelte:window onkeydowncapture={onKeydown} />

<div>
  <div class="mb-2 flex items-center justify-end">
    <button
      onclick={() => shortcutsStore.resetAll()}
      class="flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary"
    >
      <RotateCcw size={11} /> {i18n.t.resetAllShortcuts}
    </button>
  </div>
  <div class="divide-y divide-border rounded-lg border border-border bg-bg-primary/40">
    {#each SHORTCUT_IDS as id}
      {@const combo = shortcutsStore.get(id)}
      {@const changed = combo !== DEFAULT_SHORTCUTS[id]}
      <div data-shortcut={id} class="flex items-center gap-2 px-4 py-2 text-xs">
        <span class="min-w-0 flex-1 truncate text-text-primary">{name(id)}</span>
        <button
          onclick={() => (editing === id ? stop() : start(id))}
          class="min-w-[90px] rounded border px-2 py-0.5 text-center font-mono text-[11px] transition-colors
            {editing === id ? 'border-accent bg-accent/10 text-accent' : 'border-border bg-bg-primary text-text-secondary hover:bg-bg-hover'}"
        >
          {editing === id ? i18n.t.pressKeys : combo ? formatCombo(combo) : "—"}
        </button>
        <button
          onclick={() => shortcutsStore.reset(id)}
          disabled={!changed}
          title={i18n.t.resetShortcut}
          aria-label={i18n.t.resetShortcut}
          class="rounded p-0.5 text-text-muted hover:text-text-primary disabled:invisible"
        ><RotateCcw size={11} /></button>
      </div>
    {/each}
  </div>
</div>
