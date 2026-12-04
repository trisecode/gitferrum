import { repoStore, MultiRepoStore, type RepoState } from "$lib/stores/repo.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { openRepo, cloneRepo, getCommitGraph, getBranches, getStatus, watchRepo, closeRepo as closeRepoCmd, pushBranch, stashList as stashListCmd, getFileDiff, applyHunkSelection } from "$lib/services/git";
import type { HunkAction } from "$lib/types";

/** Rows loaded when a repository is opened. */
const INITIAL_ROWS = 200;

/**
 * Refresh status, commit graph and branches of a repo (the active one by
 * default). Keeps as many graph rows as were already loaded so the view does
 * not jump back to the top; the backend serves them from its cache.
 */
export async function refreshRepo(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  if (!repo) return;
  const path = repo.repoPath;
  const rows = Math.max(INITIAL_ROWS, repo.commitGraph?.nodes.length ?? 0);
  const [status, graph, branches] = await Promise.all([
    getStatus(path),
    getCommitGraph(path, 0, rows),
    getBranches(path),
  ]);
  repo.status = status;
  repo.commitGraph = graph;
  repo.branches = branches;
}

/** Re-read the working-copy file diff shown in the detail pane, if any. */
export async function reloadFileDiff(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  const ctx = repo?.diffContext;
  if (!repo || !ctx) return;
  repo.diff = await getFileDiff(repo.repoPath, ctx.path, ctx.kind, ctx.oldPath);
}

/**
 * Apply a hunk/line action to the file shown in the detail pane, then refresh
 * status and that diff. Returns false (after a toast) on failure.
 */
export async function applyHunk(
  action: HunkAction,
  hunkHeader: string,
  lines: number[] | null,
): Promise<boolean> {
  const repo = repoStore.activeRepo;
  const ctx = repo?.diffContext;
  if (!repo || !ctx) return false;
  try {
    await applyHunkSelection(repo.repoPath, ctx.path, hunkHeader, action, lines);
    toastStore.success(
      action === "stage" ? i18n.t.hunkStaged : action === "unstage" ? i18n.t.hunkUnstaged : i18n.t.changesDiscarded,
    );
    return true;
  } catch (e) {
    toastStore.error(String(e));
    return false;
  } finally {
    // Refresh even on failure: the error usually means the diff was stale.
    try {
      repo.status = await getStatus(repo.repoPath);
      await reloadFileDiff(repo);
    } catch {
      // ignore
    }
  }
}

/** Load stash list for the active repo */
export async function refreshStashes(): Promise<[number, string][]> {
  const repo = repoStore.activeRepo;
  if (!repo) return [];
  try {
    return await stashListCmd(repo.repoPath);
  } catch {
    return [];
  }
}

export async function openAndLoadRepo(path: string): Promise<void> {
  const repo = repoStore.addRepo(path);
  repo.isLoading = true;

  try {
    const status = await openRepo(path);
    repo.status = status;

    const [graph, branches] = await Promise.all([
      getCommitGraph(path, 0, INITIAL_ROWS),
      getBranches(path),
    ]);

    repo.commitGraph = graph;
    repo.branches = branches;

    await watchRepo(path);
    toastStore.success(i18n.t.repoOpened(repo.displayName));
  } catch (err) {
    repoStore.removeRepo(path);
    toastStore.error(String(err));
  } finally {
    repo.isLoading = false;
  }
}

export async function cloneAndOpenRepo(url: string, dest: string): Promise<void> {
  const repo = repoStore.addRepo(dest);
  repo.isLoading = true;

  try {
    const status = await cloneRepo(url, dest);
    repo.status = status;

    const [graph, branches] = await Promise.all([
      getCommitGraph(dest, 0, INITIAL_ROWS),
      getBranches(dest),
    ]);

    repo.commitGraph = graph;
    repo.branches = branches;

    await watchRepo(dest);
    toastStore.success(i18n.t.repoCloned(repo.displayName));
  } catch (err) {
    repoStore.removeRepo(dest);
    toastStore.error(String(err));
  } finally {
    repo.isLoading = false;
  }
}

export async function executePush(remote: string, branch: string, setUpstream: boolean): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  try {
    await pushBranch(repo.repoPath, remote, branch, setUpstream);
    await refreshRepo();
    toastStore.success(i18n.t.pushedToRemote);
  } catch (e) {
    toastStore.error(String(e));
  }
}

/** Restore repos from previous session on app startup */
export async function restoreSession(): Promise<void> {
  const { paths, active } = MultiRepoStore.getSavedSession();
  if (paths.length === 0) return;

  // Open all saved repos (skip ones that fail — they may have been deleted)
  for (const path of paths) {
    try {
      const repo = repoStore.addRepo(path);
      repo.isLoading = true;
      const status = await openRepo(path);
      repo.status = status;
      const [graph, branches] = await Promise.all([
        getCommitGraph(path, 0, INITIAL_ROWS),
        getBranches(path),
      ]);
      repo.commitGraph = graph;
      repo.branches = branches;
      await watchRepo(path);
      repo.isLoading = false;
    } catch {
      // Repo no longer exists or is invalid — remove silently
      repoStore.removeRepo(path);
    }
  }

  // Restore the active repo
  if (active && repoStore.repos.has(active)) {
    repoStore.switchTo(active);
  }
}

export async function closeAndRemoveRepo(path: string): Promise<void> {
  try {
    await closeRepoCmd(path);
  } catch {
    // Backend might fail if already removed, that's ok
  }
  repoStore.removeRepo(path);
}
