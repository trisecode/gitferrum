// Worktrees, submodules, LFS and bisect: actions with feedback and refresh.

import { repoStore, type RepoState } from "$lib/stores/repo.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import {
  bisectMark,
  bisectReset,
  bisectStart,
  lfsAction,
  lockWorktree,
  pruneWorktrees,
  removeSubmodule,
  removeWorktree,
  syncSubmodules,
  updateSubmodules,
} from "$lib/services/git";
import { refreshRepo, refreshRepoExtras, openAndLoadRepo } from "$lib/services/repo-actions";
import type { BisectState, BisectTerm, LfsAction, Worktree } from "$lib/types";

/** Run `fn` on the active repository, toast `success`, refresh. */
async function withRepo(
  fn: (repo: RepoState) => Promise<unknown>,
  success?: string,
  full = true,
): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    await fn(repo);
    if (success) toastStore.success(success);
    return true;
  } catch (e) {
    toastStore.error(String(e));
    return false;
  } finally {
    await (full ? refreshRepo(repo) : refreshRepoExtras(repo)).catch(() => {});
  }
}

/** Joins a repository path and a path inside it. */
export function joinPath(base: string, rel: string): string {
  return `${base.replace(/\/+$/, "")}/${rel.replace(/^\/+/, "")}`;
}

// ─── Worktrees ───

export function openWorktree(wt: Worktree) {
  return openAndLoadRepo(wt.path);
}

/** Asks first; asks again before throwing away uncommitted changes. */
export function confirmRemoveWorktree(wt: Worktree) {
  uiStore.confirmAction = {
    title: i18n.t.removeWorktree,
    message: i18n.t.removeWorktreeConfirm(wt.path),
    confirmLabel: i18n.t.deleteConfirm,
    run: async () => {
      const repo = repoStore.activeRepo;
      if (!repo) return;
      try {
        await removeWorktree(repo.repoPath, wt.path, false);
        toastStore.success(i18n.t.worktreeRemoved);
        await refreshRepoExtras(repo);
      } catch {
        uiStore.confirmAction = {
          title: i18n.t.removeWorktree,
          message: i18n.t.forceRemoveWorktreeConfirm(wt.path),
          confirmLabel: i18n.t.deleteConfirm,
          run: () => withRepo((r) => removeWorktree(r.repoPath, wt.path, true), i18n.t.worktreeRemoved, false).then(() => {}),
        };
      }
    },
  };
}

export function toggleWorktreeLock(wt: Worktree) {
  return withRepo((r) => lockWorktree(r.repoPath, wt.path, !wt.locked), undefined, false);
}

export function pruneMissingWorktrees() {
  return withRepo((r) => pruneWorktrees(r.repoPath), undefined, false);
}

// ─── Submodules ───

export function updateSubmodulesAction(paths: string[] = []) {
  return withRepo((r) => updateSubmodules(r.repoPath, paths), i18n.t.submodulesUpdated);
}

export function syncSubmodulesAction() {
  return withRepo((r) => syncSubmodules(r.repoPath), i18n.t.submodulesSynced, false);
}

export function confirmRemoveSubmodule(path: string) {
  uiStore.confirmAction = {
    title: i18n.t.removeSubmodule,
    message: i18n.t.removeSubmoduleConfirm(path),
    confirmLabel: i18n.t.deleteConfirm,
    run: () => withRepo((r) => removeSubmodule(r.repoPath, path), i18n.t.submoduleRemoved).then(() => {}),
  };
}

export function openSubmodule(path: string) {
  const repo = repoStore.activeRepo;
  if (repo) return openAndLoadRepo(joinPath(repo.repoPath, path));
}

// ─── LFS ───

export function lfsActionWithToast(action: LfsAction, pattern?: string) {
  const success =
    action === "install"
      ? i18n.t.lfsInstalled
      : action === "track"
        ? i18n.t.lfsTracked(pattern ?? "")
        : action === "untrack"
          ? i18n.t.lfsUntracked(pattern ?? "")
          : i18n.t.lfsPulled;
  return withRepo((r) => lfsAction(r.repoPath, action, pattern), success);
}

// ─── Bisect ───

function setBisect(repo: RepoState, st: BisectState) {
  repo.bisect = st.active ? st : null;
}

/** Starts with `good` as the known good commit and HEAD as bad. */
export function startBisect(good: string) {
  return withRepo(async (r) => setBisect(r, await bisectStart(r.repoPath, null, [good])), i18n.t.bisectStarted);
}

/** Marks `rev` (the commit under test by default); starts bisect on a first "bad". */
export function markBisect(term: BisectTerm, rev?: string) {
  return withRepo(async (r) => {
    const st = r.bisect?.active
      ? await bisectMark(r.repoPath, term, rev)
      : await bisectStart(r.repoPath, term === "bad" ? (rev ?? null) : null, term === "good" && rev ? [rev] : []);
    setBisect(r, st);
    if (st.culprit) uiStore.revealRequest = { oid: st.culprit, seq: Date.now() };
  });
}

export function stopBisect() {
  return withRepo(async (r) => {
    await bisectReset(r.repoPath);
    r.bisect = null;
  }, i18n.t.bisectStopped);
}

/** What bisect knows about a commit, for the graph. */
export function bisectMarkOf(st: BisectState | null, oid: string): BisectTerm | null {
  if (!st) return null;
  if (st.bad === oid) return "bad";
  if (st.good.includes(oid)) return "good";
  if (st.skipped.includes(oid)) return "skip";
  return null;
}
