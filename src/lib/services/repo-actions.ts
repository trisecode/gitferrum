import { repoStore, MultiRepoStore, type RepoState } from "$lib/stores/repo.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { openRepo, cloneRepo, initRepo, ignorePaths, rebaseProgress, pendingFixups, getCommitGraph, refreshCommitGraph, getBranches, getStatus, watchRepo, closeRepo as closeRepoCmd, pushBranch, stashList as stashListCmd, stashShow, stashAction, stashBranch, getFileDiff, getDiff, applyHunkSelection, getRepoState, fetchRepo, pullRepo, checkPushStatus, getUndoState, applyUndoStep, forgeRepo, forgePullRequests, forgeIssues, forgeCiStatuses, checkoutPullRequest, compareRefs, bisectState, listWorktrees, listSubmodules, lfsStatus, flowState } from "$lib/services/git";
import { withNetwork, CANCELLED, errorMessage, parseGitError } from "$lib/services/network";
import { networkStore } from "$lib/stores/network.svelte";
import { pruneFilter, saveFilter, fullRefName } from "$lib/utils/graph-filter";
import type { ChangeKind, StashEntry, GraphFilter, FileView, HunkAction, NetworkCall, PullRequest, PullResult, UndoStep } from "$lib/types";
import { uiStore, MIN_RIGHT_WIDTH } from "$lib/stores/ui.svelte";
import { ciTargets } from "$lib/utils/forge";

/** Rows loaded when a repository is opened. */
const INITIAL_ROWS = 200;

/**
 * Refresh status, commit graph and branches of a repo (the active one by
 * default). Keeps as many graph rows as were already loaded so the view does
 * not jump back to the top; the backend serves them from its cache.
 */
/** Latest refresh started per repository: an older one finishing later is stale. */
const refreshGeneration = new Map<string, number>();

export async function refreshRepo(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  if (!repo) return;
  const path = repo.repoPath;
  const generation = (refreshGeneration.get(path) ?? 0) + 1;
  refreshGeneration.set(path, generation);
  const rows = Math.max(INITIAL_ROWS, repo.commitGraph?.nodes.length ?? 0);
  const [status, graph, branches, operation, undo, bisect, rebase, fixups] = await Promise.all([
    getStatus(path),
    // Unchanged refs (most watcher events): keep the rows already shown.
    refreshCommitGraph(path, rows, repo.graphFilter, repo.commitGraph?.version ?? null),
    getBranches(path),
    getRepoState(path),
    getUndoState(path),
    bisectState(path).catch(() => null),
    rebaseProgress(path).catch(() => null),
    pendingFixups(path).catch(() => []),
  ]);
  // Read before a change a newer refresh already saw (e.g. bisect reset).
  if (refreshGeneration.get(path) !== generation) return;
  repo.bisect = bisect?.active ? bisect : null;
  // Worktrees, submodules and LFS feed the sidebar: no need to wait.
  void refreshRepoExtras(repo);
  repo.status = status;
  repo.head = undo.head;
  repo.undo = undo.undo;
  // A redo only applies while HEAD is where the undo left it.
  if (repo.redo && repo.redo.head !== undo.head) repo.redo = null;
  if (graph) repo.commitGraph = graph;
  repo.branches = branches;
  // Forget hidden / solo branches that no longer exist.
  const pruned = pruneFilter(repo.graphFilter, new Set(branches.map(fullRefName)));
  if (pruned !== repo.graphFilter) setGraphFilter(repo, pruned);
  repo.operation = operation;
  repo.rebase = operation === "rebase" ? rebase : null;
  repo.fixups = fixups;
  // The file in the conflict editor may have been resolved elsewhere.
  if (repo.conflictPath && !status.conflicted.includes(repo.conflictPath)) {
    repo.conflictPath = null;
  }
}

/** Worktrees, submodules and LFS status (each may fail on its own). */
export async function refreshRepoExtras(repo: RepoState): Promise<void> {
  const path = repo.repoPath;
  const [worktrees, submodules, lfs, flow] = await Promise.all([
    listWorktrees(path).catch(() => []),
    listSubmodules(path).catch(() => []),
    lfsStatus(path).catch(() => null),
    flowState(path).catch(() => null),
    refreshStashes(repo),
  ]);
  repo.worktrees = worktrees;
  repo.flow = flow;
  repo.submodules = submodules;
  repo.lfs = lfs;
}

/** Change what the graph shows, remember it for the repository, and reload. */
let filterGeneration = 0;

export async function setGraphFilter(repo: RepoState, filter: GraphFilter): Promise<void> {
  repo.graphFilter = filter;
  saveFilter(repo.repoPath, filter);
  repo.multiSelect = [];
  const generation = ++filterGeneration;
  const rows = Math.max(INITIAL_ROWS, repo.commitGraph?.nodes.length ?? 0);
  try {
    const graph = await getCommitGraph(repo.repoPath, 0, rows, filter);
    // A newer filter may have been applied while this one loaded.
    if (generation === filterGeneration) repo.commitGraph = graph;
  } catch (e) {
    toastStore.error(String(e));
  }
}

/**
 * Handle the result of a step that can stop on conflicts (merge, rebase,
 * continue, skip, cherry-pick...): refresh, then either report success or
 * point the user at the conflicts.
 */
export async function handleOperationResult(result: PullResult, successMessage: string): Promise<void> {
  await refreshRepo();
  if (result.has_conflicts) {
    toastStore.error(i18n.t.conflictsFound(result.conflict_files.length));
    uiStore.detailPaneOpen = false;
    uiStore.changesPanelOpen = true;
  } else if (repoStore.activeRepo?.rebase?.editing) {
    // Stopped at an "edit" step: not done yet.
    const r = repoStore.activeRepo.rebase;
    toastStore.show(i18n.t.rebaseStoppedToEdit((r.editing ?? "").slice(0, 7)));
  } else {
    toastStore.success(successMessage);
  }
}

/** Space the commit list keeps when the detail pane widens itself. */
const MIN_CENTER_WIDTH = 420;

/** Widen the detail pane to `share` of the window, leaving the commit list usable. */
function widenDetailPane(share: number): void {
  const sidebar = uiStore.sidebarCollapsed ? 48 : 240;
  const room = window.innerWidth - sidebar - MIN_CENTER_WIDTH;
  const wide = Math.round(Math.min(window.innerWidth * share, room));
  if (uiStore.rightPanelWidth < Math.max(MIN_RIGHT_WIDTH, wide - 100)) uiStore.setRightPanelWidth(wide);
}

/** Open a conflicted file in the conflict editor, widening the panel. */
export function openConflictEditor(path: string): void {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  repo.conflictPath = path;
  repo.fileView = null;
  repo.prView = null;
  repo.selectedCommit = null;
  repo.diff = null;
  repo.diffContext = null;
  uiStore.openDetailPane();
  widenDetailPane(0.6);
}

/** Re-read the working-copy file diff shown in the detail pane, if any. */
export async function reloadFileDiff(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  const ctx = repo?.diffContext;
  if (!repo || !ctx) return;
  repo.diff = await getFileDiff(repo.repoPath, ctx.path, ctx.kind, ctx.oldPath, uiStore.ignoreWhitespace);
}

/** Re-read whatever diff the detail pane shows (after a diff option changed). */
export async function reloadDiff(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  if (!repo) return;
  try {
    if (repo.selectedCommit) {
      const oid = repo.selectedCommit.oid;
      const diff = await getDiff(repo.repoPath, oid, undefined, uiStore.ignoreWhitespace);
      if (repo.selectedCommit?.oid === oid) repo.diff = diff;
    } else if (repo.stashView && !repo.diffContext) {
      await loadStash(repo);
    } else if (repo.compare && !repo.diffContext) {
      await loadCompare(repo);
    } else {
      await reloadFileDiff(repo);
    }
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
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

/** Re-read the repository's stashes (the sidebar list follows). */
export async function refreshStashes(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  if (!repo) return;
  try {
    repo.stashes = await stashListCmd(repo.repoPath);
  } catch {
    repo.stashes = [];
  }
  // The stash shown may be gone (popped, dropped) or have moved down.
  const view = repo.stashView;
  if (view) {
    const now = repo.stashes.find((s) => s.oid === view.stash.oid);
    if (!now) repo.stashView = null;
    else if (now.index !== view.stash.index) view.stash = now;
  }
}

export async function openAndLoadRepo(path: string): Promise<void> {
  const repo = repoStore.addRepo(path);
  repo.isLoading = true;

  try {
    repo.status = await openRepo(path);
    await refreshRepo(repo);

    await watchRepo(path);
    toastStore.success(i18n.t.repoOpened(repo.displayName));
  } catch (err) {
    repoStore.removeRepo(path);
    toastStore.error(String(err));
  } finally {
    repo.isLoading = false;
  }
}

/** Clone, then open the clone. Returns whether it worked. */
export async function cloneAndOpenRepo(url: string, dest: string): Promise<boolean> {
  try {
    const status = await withNetwork("clone", dest, (call) => cloneRepo(url, dest, call));
    if (status === CANCELLED) {
      toastStore.show(i18n.t.operationCancelled);
      return false;
    }
    const repo = repoStore.addRepo(dest);
    repo.status = status;
    await refreshRepo(repo);
    await watchRepo(dest);
    toastStore.success(i18n.t.repoCloned(repo.displayName));
    return true;
  } catch (err) {
    toastStore.error(errorMessage(err));
    return false;
  }
}

/** Add a `.gitignore` line (and stop tracking `untrack`), then refresh. */
export async function ignoreAction(pattern: string, untrack: string[] = []): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    const added = await ignorePaths(repo.repoPath, pattern, untrack);
    if (untrack.length > 0) toastStore.success(i18n.t.ignoredUntracked(pattern));
    else if (added) toastStore.success(i18n.t.ignoredAdded(pattern));
    else toastStore.show(i18n.t.ignoredAlready(pattern));
    await refreshRepo(repo);
    return true;
  } catch (err) {
    toastStore.error(errorMessage(err));
    return false;
  }
}

/** Make a new repository, then open it. Returns whether it worked. */
export async function initAndOpenRepo(path: string, branch: string, readme: boolean): Promise<boolean> {
  try {
    const { status, warning } = await initRepo(path, branch, readme);
    const repo = repoStore.addRepo(path);
    repo.status = status;
    await refreshRepo(repo);
    await watchRepo(path);
    if (warning) toastStore.error(i18n.t.repoInitNoCommit(warning));
    else toastStore.success(i18n.t.repoInitialized(repo.displayName));
    return true;
  } catch (err) {
    const msg = errorMessage(err);
    // The backend's text for the one refusal that is not a mistake.
    toastStore.error(msg.includes("is a repository already") ? i18n.t.repoInitExists : msg);
    return false;
  }
}

/**
 * Fetch every remote of a repository (or just `remote`). `silent` is for
 * background fetches: no prompts, no toasts.
 */
export async function fetchAction(
  repo: RepoState | null = repoStore.activeRepo,
  { remote = null, silent = false }: { remote?: string | null; silent?: boolean } = {},
): Promise<void> {
  if (!repo || networkStore.forRepo(repo.repoPath)) return;
  const path = repo.repoPath;
  try {
    const done = await withNetwork(
      "fetch",
      path,
      (call) => fetchRepo(path, remote, call),
      { interactive: !silent },
    );
    await refreshRepo(repo);
    if (done !== CANCELLED && !silent) {
      toastStore.success(remote ? i18n.t.fetchedRemote(remote) : i18n.t.fetchedFromRemote);
    }
  } catch (e) {
    if (!silent) toastStore.error(errorMessage(e));
  }
}

export async function pullAction(): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo || networkStore.forRepo(repo.repoPath)) return;
  const path = repo.repoPath;
  try {
    const result = await withNetwork("pull", path, (call) => pullRepo(path, uiStore.pullMode, call));
    if (result === CANCELLED) {
      await refreshRepo(repo);
      return;
    }
    await handleOperationResult(result, i18n.t.pulledFromRemote);
  } catch (e) {
    toastStore.error(errorMessage(e));
    await refreshRepo(repo);
  }
}

/** Push the current branch, asking first when it has no upstream yet. */
export async function pushAction(): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo || networkStore.forRepo(repo.repoPath)) return;
  try {
    const status = await checkPushStatus(repo.repoPath);
    if (!status.has_remote) {
      toastStore.error(i18n.t.noRemotesConfigured);
      uiStore.remotesDialogOpen = true;
    } else if (!status.has_upstream) {
      uiStore.pushConfirm = { branch: status.branch_name, remote: status.remote_name };
    } else {
      await executePush(status.remote_name, status.branch_name, false);
    }
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
}

export async function executePush(remote: string, branch: string, setUpstream: boolean, force = false): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  const path = repo.repoPath;
  try {
    const done = await withNetwork("push", path, (call) =>
      pushBranch(path, remote, branch, setUpstream, force, call),
    );
    await refreshRepo(repo);
    if (done !== CANCELLED) toastStore.success(i18n.t.pushedToRemote);
  } catch (e) {
    if (parseGitError(e).code === "push-rejected" && !force) {
      networkStore.pushRejected = { remote, branch, setUpstream };
    } else {
      toastStore.error(errorMessage(e));
    }
  }
}

/**
 * Run a smaller remote update (delete a remote branch or tag, push a tag)
 * with progress and sign-in. Returns whether it completed.
 */
export async function remoteUpdate(run: (call: NetworkCall) => Promise<void>, success: string): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    const done = await withNetwork("remote", repo.repoPath, run);
    await refreshRepo(repo);
    if (done === CANCELLED) return false;
    toastStore.success(success);
    return true;
  } catch (e) {
    toastStore.error(errorMessage(e));
    return false;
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
      repo.status = await openRepo(path);
      await refreshRepo(repo);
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

// ─── Undo / redo ───

/** "Commit: fix login", for tooltips and toasts. */
export function describeUndo(step: UndoStep): string {
  const kind = i18n.t.undoKinds[step.kind] ?? i18n.t.undoKinds.other;
  return step.summary ? `${kind}: ${step.summary}` : kind;
}

async function runUndoStep(repo: RepoState, step: UndoStep, direction: "undo" | "redo"): Promise<void> {
  try {
    const reverse = await applyUndoStep(repo.repoPath, step);
    await refreshRepo(repo);
    repo.redo = direction === "undo" ? reverse : null;
    const what = describeUndo(step);
    toastStore.success(direction === "undo" ? i18n.t.undone(what) : i18n.t.redone(what));
  } catch (e) {
    toastStore.error(errorMessage(e));
    await refreshRepo(repo);
  }
}

/** Undo the last action; asks first when it removes pushed commits. */
export async function undoAction(confirmed = false): Promise<void> {
  const repo = repoStore.activeRepo;
  const step = repo?.undo;
  if (!repo || !step) return;
  if (step.pushed && !confirmed) {
    uiStore.undoPushedConfirm = true;
    return;
  }
  await runUndoStep(repo, step, "undo");
}

export async function redoAction(): Promise<void> {
  const repo = repoStore.activeRepo;
  if (repo?.redo) await runUndoStep(repo, repo.redo, "redo");
}

// ─── File history and blame ───

/** Show a file's history or blame in the detail pane. */
export function openFileView(view: FileView): void {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  repo.fileView = view;
  repo.conflictPath = null;
  uiStore.openDetailPane();
  widenDetailPane(0.55);
}

/** Open a working-copy file in the in-app editor. */
export function openEditor(path: string): void {
  openFileView({ mode: "edit", path, rev: null });
}

/** Show the working-copy changes of `path` (unstaged first, else untracked, else staged). */
export async function openWorkingDiff(path: string): Promise<void> {
  const repo = repoStore.activeRepo;
  const status = repo?.status;
  if (!repo || !status) return;
  const unstaged = status.unstaged.find((f) => f.path === path);
  const staged = status.staged.find((f) => f.path === path);
  const kind: ChangeKind | null = unstaged ? "unstaged" : status.untracked.includes(path) ? "untracked" : staged ? "staged" : null;
  if (!kind) {
    toastStore.show(i18n.t.noChangesInFile);
    return;
  }
  const oldPath = (kind === "staged" ? staged : unstaged)?.old_path ?? null;
  try {
    repo.diff = await getFileDiff(repo.repoPath, path, kind, oldPath, uiStore.ignoreWhitespace);
    repo.diffContext = { kind, path, oldPath };
    repo.fileView = null;
    repo.conflictPath = null;
    repo.selectedCommit = null;
    repo.prView = null;
    repo.stashView = null;
    uiStore.openDetailPane();
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
}

// ─── Hosting services: pull requests, issues, CI ───

/**
 * Detect the hosting service and load open pull requests, issues and the CI
 * status of the commits that matter. Without `interactive`, a missing token
 * only marks the repository as needing sign-in instead of prompting.
 */
export async function loadPullRequests(
  repo: RepoState | null = repoStore.activeRepo,
  { interactive = false }: { interactive?: boolean } = {},
): Promise<void> {
  if (!repo) return;
  const path = repo.repoPath;
  try {
    repo.forge = await forgeRepo(path);
    if (!repo.forge) {
      repo.pullRequests = null;
      repo.issues = null;
      return;
    }
    // A background load stays quiet: no activity bar, no sign-in prompt.
    const prs = interactive
      ? await withNetwork("forge", path, (call) => forgePullRequests(path, call))
      : await forgePullRequests(path);
    if (prs === CANCELLED) return;
    repo.pullRequests = prs;
    repo.forgeNeedsAuth = false;
    // Signed in by now: these use the stored (or just remembered) token.
    const [issues] = await Promise.all([forgeIssues(path).catch(() => []), loadCi(repo)]);
    repo.issues = issues;
  } catch (e) {
    if (parseGitError(e).code === "auth-required") {
      repo.forgeNeedsAuth = true;
    } else {
      repo.pullRequests ??= [];
      repo.issues ??= [];
      if (interactive) toastStore.error(errorMessage(e));
    }
  }
}

/** CI status for `shas`, or for the commits that matter (see ciTargets). */
export async function loadCi(repo: RepoState, shas?: string[]): Promise<void> {
  if (!repo.forge || repo.forgeNeedsAuth) return;
  const nodes = repo.commitGraph?.nodes ?? [];
  const headOid = nodes.find((n) => n.refs.some((r) => r.is_head))?.oid ?? null;
  const targets = shas ?? ciTargets(nodes, repo.pullRequests, headOid);
  if (targets.length === 0) return;
  try {
    const found = await forgeCiStatuses(repo.repoPath, targets);
    repo.ci = { ...repo.ci, ...found };
  } catch {
    // CI badges are a nicety: never interrupt for them.
  }
}

export async function checkoutPullRequestAction(pr: PullRequest): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo?.forge) return;
  const path = repo.repoPath;
  try {
    const branch = await withNetwork("fetch", path, (call) => checkoutPullRequest(path, pr, call));
    await refreshRepo(repo);
    if (branch !== CANCELLED) toastStore.success(i18n.t.prCheckedOut(branch));
  } catch (e) {
    toastStore.error(errorMessage(e));
    await refreshRepo(repo);
  }
}

// ─── Compare ───

let compareSeq = 0;

/**
 * Compare two branches, tags or commits in the detail pane. `sinceBase`
 * shows only what `to` changed since the two diverged.
 */
export async function openCompare(
  from: string,
  to: string,
  labels: { from: string; to: string },
  sinceBase = true,
): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  repo.compare = { from, to, fromLabel: labels.from, toLabel: labels.to, sinceBase, result: null, loading: true, error: null };
  repo.stashView = null;
  repo.selectedCommit = null;
  repo.diff = null;
  repo.diffContext = null;
  repo.conflictPath = null;
  repo.fileView = null;
  repo.prView = null;
  repo.multiSelect = [];
  uiStore.openDetailPane();
  widenDetailPane(0.5);
  await loadCompare(repo);
}

/** Load (again) the comparison shown in the detail pane. */
export async function loadCompare(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  const c = repo?.compare;
  if (!repo || !c) return;
  const seq = ++compareSeq;
  c.loading = true;
  c.error = null;
  try {
    const result = await compareRefs(repo.repoPath, c.from, c.to, c.sinceBase, uiStore.ignoreWhitespace);
    if (seq === compareSeq && repo.compare) repo.compare.result = result;
  } catch (e) {
    if (seq === compareSeq && repo.compare) repo.compare.error = errorMessage(e);
  } finally {
    if (seq === compareSeq && repo.compare) repo.compare.loading = false;
  }
}

/** Compare the other way round: what `from` has that `to` does not. */
export function swapCompare(): Promise<void> {
  const c = repoStore.activeRepo?.compare;
  if (!c) return Promise.resolve();
  [c.from, c.to] = [c.to, c.from];
  [c.fromLabel, c.toLabel] = [c.toLabel, c.fromLabel];
  c.result = null;
  return loadCompare();
}

export function setCompareMode(sinceBase: boolean): Promise<void> {
  const c = repoStore.activeRepo?.compare;
  if (!c || c.sinceBase === sinceBase) return Promise.resolve();
  c.sinceBase = sinceBase;
  return loadCompare();
}

// ─── Stashes ───

/** Show what a stash holds in the detail pane. */
export async function openStash(stash: StashEntry): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  repo.stashView = { stash, diff: null, error: null };
  repo.compare = null;
  repo.selectedCommit = null;
  repo.diff = null;
  repo.diffContext = null;
  repo.conflictPath = null;
  repo.fileView = null;
  repo.prView = null;
  uiStore.openDetailPane();
  await loadStash(repo);
}

export async function loadStash(repo: RepoState | null = repoStore.activeRepo): Promise<void> {
  const view = repo?.stashView;
  if (!repo || !view) return;
  const oid = view.stash.oid;
  try {
    const diff = await stashShow(repo.repoPath, view.stash, uiStore.ignoreWhitespace);
    if (repo.stashView?.stash.oid === oid) repo.stashView.diff = diff;
  } catch (e) {
    if (repo.stashView?.stash.oid === oid) repo.stashView.error = errorMessage(e);
  }
}

/** Apply, pop or drop a stash, then refresh. Resolves false after a toast on failure. */
export async function runStashAction(action: "apply" | "pop" | "drop", stash: StashEntry): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    await stashAction(repo.repoPath, action, stash);
    toastStore.success(
      action === "apply" ? i18n.t.stashApplied(stash.index) : action === "pop" ? i18n.t.stashPopped : i18n.t.stashDropped(stash.index),
    );
    return true;
  } catch (e) {
    toastStore.error(errorMessage(e));
    return false;
  } finally {
    // A conflicting apply still changes files; refresh either way.
    await refreshRepo(repo);
    await refreshStashes(repo);
  }
}

/** Ask, then drop a stash for good. */
export function confirmDropStash(stash: StashEntry): void {
  uiStore.confirmAction = {
    title: i18n.t.dropStashTitle,
    message: i18n.t.confirmDropStash,
    confirmLabel: i18n.t.dropStash,
    run: async () => {
      await runStashAction("drop", stash);
    },
  };
}

export async function stashToBranch(stash: StashEntry, name: string): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    await stashBranch(repo.repoPath, stash, name.trim());
    toastStore.success(i18n.t.stashBranchCreated(name.trim()));
    return true;
  } catch (e) {
    toastStore.error(errorMessage(e));
    return false;
  } finally {
    await refreshRepo(repo);
    await refreshStashes(repo);
  }
}
