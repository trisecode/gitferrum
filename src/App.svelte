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
  import { openAndLoadRepo, refreshRepo, reloadFileDiff, restoreSession, fetchAction, undoAction, redoAction } from "$lib/services/repo-actions";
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

  // Global keyboard shortcuts
  async function handleKeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;

    // Cmd+K or Shift+Cmd+P: command palette
    if (mod && (e.key.toLowerCase() === "k" || (e.shiftKey && e.key.toLowerCase() === "p"))) {
      e.preventDefault();
      uiStore.paletteOpen = !uiStore.paletteOpen;
      return;
    }

    // Cmd+O: Open repository (adds, doesn't replace)
    if (mod && e.key === "o") {
      e.preventDefault();
      const selected = await open({ directory: true, multiple: false });
      if (!selected) return;
      const path = typeof selected === "string" ? selected : selected[0];
      if (!path) return;
      await openAndLoadRepo(path);
      return;
    }

    // Cmd+Z / Shift+Cmd+Z: undo / redo the last git action. Text fields
    // keep their own undo.
    if (mod && e.key.toLowerCase() === "z" && repoStore.isRepoOpen && !isTextInput(e.target)) {
      e.preventDefault();
      if (e.shiftKey) await redoAction();
      else await undoAction();
      return;
    }

    // Cmd+F: Search commits
    if (mod && e.key === "f" && repoStore.isRepoOpen) {
      e.preventDefault();
      uiStore.openSearch();
      return;
    }

    // Cmd+Enter: Open commit dialog
    if (mod && e.key === "Enter" && repoStore.isRepoOpen) {
      e.preventDefault();
      uiStore.commitDialogOpen = true;
      return;
    }

    // Escape: Close detail pane or commit dialog
    if (e.key === "Escape") {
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
