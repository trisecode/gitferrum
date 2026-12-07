<script lang="ts">
  import AppShell from "$lib/components/AppShell.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import UpdateChecker from "$lib/components/UpdateChecker.svelte";
  import CommandPalette from "$lib/components/CommandPalette.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { setupWatcher } from "$lib/services/watcher";
  import { open } from "@tauri-apps/plugin-dialog";
  import { openAndLoadRepo, refreshRepo, reloadFileDiff, restoreSession, fetchAction, pullAction, pushAction, undoAction, redoAction } from "$lib/services/repo-actions";
  import { shortcutsStore } from "$lib/stores/shortcuts.svelte";
  import { comboFromEvent, hasCommandModifier, isMac, type ShortcutId } from "$lib/utils/keymap";
  import "$lib/stores/theme.svelte";
  import { listenNetworkProgress } from "$lib/services/network";

  // Restore previous session on startup (once)
  let sessionRestored = false;
  $effect(() => {
    if (!sessionRestored) {
      sessionRestored = true;
      restoreSession();
    }
  });

  // Global watcher: listens for repo-changed events with repo path payload
  $effect(() => {
    let unlisten: (() => void) | undefined;

    setupWatcher(async (changedPath: string) => {
      const repo = repoStore.repos.get(changedPath);
      if (!repo) return;
      try {
        // Also picks up commits/branches made outside the app (e.g. terminal).
        // Cheap when refs are unchanged: the backend serves the cached graph.
        await refreshRepo(repo);
        // Keep an open working-copy diff in sync with edits made elsewhere.
        await reloadFileDiff(repo);
      } catch {
        // Silently ignore watcher refresh errors
      }
    }).then((fn) => (unlisten = fn));

    return () => unlisten?.();
  });

  // Progress of clone/fetch/pull/push
  $effect(() => {
    let unlisten: (() => void) | undefined;
    listenNetworkProgress().then((fn) => (unlisten = fn));
    return () => unlisten?.();
  });

  // Background fetch of every open repository
  $effect(() => {
    const minutes = uiStore.autoFetchMinutes;
    if (!minutes) return;
    const timer = setInterval(() => {
      for (const repo of repoStore.repos.values()) {
        fetchAction(repo, { silent: true });
      }
    }, minutes * 60_000);
    return () => clearInterval(timer);
  });

  // Show errors as toasts
  $effect(() => {
    const repo = repoStore.activeRepo;
    if (repo?.error) {
      toastStore.error(repo.error);
      repo.error = null;
    }
  });

  function isTextInput(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable);
  }

  async function openRepository() {
    const selected = await open({ directory: true, multiple: false });
    if (!selected) return;
    const path = typeof selected === "string" ? selected : selected[0];
    if (path) await openAndLoadRepo(path);
  }

  /** What each configurable shortcut does; false = not available now. */
  const actions: Record<ShortcutId, () => unknown | false> = {
    palette: () => {
      uiStore.paletteFiles = false;
      uiStore.paletteOpen = !uiStore.paletteOpen;
    },
    openRepo: () => openRepository(),
    commit: () => repoStore.isRepoOpen && (uiStore.commitDialogOpen = true),
    search: () => repoStore.isRepoOpen && uiStore.openSearch(),
    undo: () => repoStore.isRepoOpen && undoAction(),
    redo: () => repoStore.isRepoOpen && redoAction(),
    fetch: () => repoStore.isRepoOpen && fetchAction(),
    pull: () => repoStore.isRepoOpen && pullAction(),
    push: () => repoStore.isRepoOpen && pushAction(),
    newBranch: () => repoStore.isRepoOpen && (uiStore.createBranch = { startPoint: "", label: "HEAD" }),
    toggleSidebar: () => repoStore.isRepoOpen && uiStore.toggleSidebar(),
    toggleTerminal: () => repoStore.isRepoOpen && (uiStore.terminalOpen = !uiStore.terminalOpen),
    showChanges: () => {
      if (!repoStore.isRepoOpen) return false;
      uiStore.detailPaneOpen = false;
      uiStore.changesPanelOpen = true;
    },
    filter: () => repoStore.isRepoOpen && (uiStore.filterBarOpen = !uiStore.filterBarOpen),
    settings: () => (uiStore.settingsOpen = true),
    launchpad: () => (uiStore.launchpadOpen = !uiStore.launchpadOpen),
    openFile: () => {
      if (!repoStore.isRepoOpen) return false;
      uiStore.paletteFiles = true;
      uiStore.paletteOpen = true;
    },
  };

  // Global keyboard shortcuts (configurable in Settings → Shortcuts)
  async function handleKeydown(e: KeyboardEvent) {
    if (shortcutsStore.recording) return;
    // The editor already handled it (its own search, undo, Escape...). The path,
    // not the target: closing the search panel removes the field that got the key.
    if (e.defaultPrevented && e.composedPath().some((n) => n instanceof HTMLElement && n.classList.contains("cm-editor"))) return;
    const combo = comboFromEvent(e);
    const id = combo ? shortcutsStore.match(combo) : null;
    if (id && combo) {
      const target = e.target as HTMLElement | null;
      // Text fields keep their own undo and plain typing.
      if (isTextInput(target) && (id === "undo" || id === "redo" || !hasCommandModifier(combo))) return;
      // In the terminal, Ctrl+letter belongs to the shell (off macOS).
      if (target?.closest("[data-terminal-panel]") && id !== "toggleTerminal" && !isMac()) return;
      if (actions[id]() !== false) e.preventDefault();
      return;
    }

    // Escape: Close detail pane or commit dialog (the terminal keeps its own Escape)
    if (e.key === "Escape" && !(e.target as HTMLElement | null)?.closest?.("[data-terminal-panel]")) {
      if (uiStore.commitDialogOpen) {
        uiStore.commitDialogOpen = false;
      } else if (uiStore.detailPaneOpen) {
        uiStore.closeDetailPane();
        if (repoStore.activeRepo) {
          repoStore.activeRepo.selectedCommit = null;
          repoStore.activeRepo.diff = null;
          repoStore.activeRepo.diffContext = null;
        }
      }
      return;
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<AppShell />
<Toast />
<UpdateChecker />
<CommandPalette />
