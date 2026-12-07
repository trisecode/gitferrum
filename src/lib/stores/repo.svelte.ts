import { loadFilter } from "$lib/utils/graph-filter";
import type { FlowState, PendingFixup, RebaseProgress, StashEntry, CompareState, BisectState, LfsStatus, Submodule, Worktree, GraphFilter, CommitGraph, CommitNode, DiffContext, DiffResult, FileView, ForgeRepo, PullRequest, Issue, CiStatus, RefLabel, RepoOperation, RepoStatus, UndoStep } from "$lib/types";

export class RepoState {
  repoPath = $state("");
  branches = $state<RefLabel[]>([]);
  // Raw: the graph can hold tens of thousands of nodes and is always replaced
  // as a whole, so deep reactivity would only cost memory and time.
  commitGraph = $state.raw<CommitGraph | null>(null);
  selectedCommit = $state<CommitNode | null>(null);
  diff = $state<DiffResult | null>(null);
  /** Set when `diff` shows a working-copy file (enables hunk actions). */
  diffContext = $state<DiffContext | null>(null);
  /** Conflicted file open in the conflict editor (detail pane). */
  conflictPath = $state<string | null>(null);
  /** Merge / rebase / cherry-pick / revert in progress, if any. */
  operation = $state<RepoOperation>("normal");
  /** The interactive rebase in progress: progress, and the commit it stopped at to edit. */
  rebase = $state<RebaseProgress | null>(null);
  /** `fixup!` commits on the current branch waiting to be folded in. */
  fixups = $state<PendingFixup[]>([]);
  status = $state<RepoStatus | null>(null);
  /** Current HEAD commit (null in an empty repository). */
  head = $state<string | null>(null);
  /** What Undo would do now. */
  undo = $state<UndoStep | null>(null);
  /** Reverses the last undo while HEAD has not moved since. */
  redo = $state<UndoStep | null>(null);
  /** File history or blame shown in the detail pane. */
  fileView = $state<FileView | null>(null);
  /** GitHub / GitLab / Bitbucket repository behind a remote, if any. */
  forge = $state<ForgeRepo | null>(null);
  /** Open pull requests; null until loaded. */
  pullRequests = $state<PullRequest[] | null>(null);
  /** The service needs a token before pull requests can be listed. */
  forgeNeedsAuth = $state(false);
  /** Open issues; null until loaded. */
  issues = $state<Issue[] | null>(null);
  /** CI status by commit, for what has been asked so far. */
  ci = $state<Record<string, CiStatus>>({});
  /** Pull request shown for review in the detail pane. */
  prView = $state<number | null>(null);
  /** Which branches the graph shows and which commits it dims. */
  graphFilter = $state<GraphFilter>(loadFilter(""));
  /** Linked worktrees (the main one first); empty until loaded. */
  worktrees = $state<Worktree[]>([]);
  submodules = $state<Submodule[]>([]);
  lfs = $state<LfsStatus | null>(null);
  /** Git Flow settings; null until loaded. */
  flow = $state<FlowState | null>(null);
  /** A Git Flow finish that stopped on conflicts, to finish again. */
  flowPaused = $state<string | null>(null);
  /** `git bisect` in progress, if any. */
  bisect = $state<BisectState | null>(null);
  stashes = $state<StashEntry[]>([]);
  /** Stash shown in the detail pane, with what it holds once loaded. */
  stashView = $state<{ stash: StashEntry; diff: DiffResult | null; error: string | null } | null>(null);
  /** Two branches or commits compared in the detail pane. */
  compare = $state<CompareState | null>(null);
  /** Commits picked with Cmd/Shift-click, in click order. */
  multiSelect = $state<string[]>([]);
  isLoading = $state(false);
  error = $state<string | null>(null);

  currentBranch = $derived(this.status?.branch ?? null);
  hasUnstagedChanges = $derived(
    (this.status?.unstaged.length ?? 0) > 0 || (this.status?.untracked.length ?? 0) > 0,
  );
  hasStagedChanges = $derived((this.status?.staged.length ?? 0) > 0);
  displayName = $derived(this.repoPath.split("/").pop() ?? this.repoPath);

  constructor(path: string) {
    this.repoPath = path;
    this.graphFilter = loadFilter(path);
  }
}

export class MultiRepoStore {
  repos = $state<Map<string, RepoState>>(new Map());
  activeRepoId = $state<string | null>(null);

  // Active repo reference
  activeRepo = $derived(
    this.activeRepoId ? this.repos.get(this.activeRepoId) ?? null : null,
  );

  // List for the switcher UI
  openRepos = $derived(Array.from(this.repos.values()));
  isAnyRepoOpen = $derived(this.repos.size > 0);

  // Compatibility shims — read-only delegates to activeRepo
  // This allows existing components to keep reading repoStore.branches etc.
  repoPath = $derived(this.activeRepo?.repoPath ?? null);
  branches = $derived(this.activeRepo?.branches ?? []);
  commitGraph = $derived(this.activeRepo?.commitGraph ?? null);
  selectedCommit = $derived(this.activeRepo?.selectedCommit ?? null);
  diff = $derived(this.activeRepo?.diff ?? null);
  status = $derived(this.activeRepo?.status ?? null);
  isLoading = $derived(this.activeRepo?.isLoading ?? false);
  error = $derived(this.activeRepo?.error ?? null);
  currentBranch = $derived(this.activeRepo?.currentBranch ?? null);
  isRepoOpen = $derived(this.activeRepoId !== null);
  hasUnstagedChanges = $derived(this.activeRepo?.hasUnstagedChanges ?? false);
  hasStagedChanges = $derived(this.activeRepo?.hasStagedChanges ?? false);

  addRepo(path: string): RepoState {
    const existing = this.repos.get(path);
    if (existing) {
      this.activeRepoId = path;
      return existing;
    }
    const state = new RepoState(path);
    this.repos = new Map(this.repos).set(path, state);
    this.activeRepoId = path;
    this.persist();
    return state;
  }

  removeRepo(path: string) {
    const newMap = new Map(this.repos);
    newMap.delete(path);
    this.repos = newMap;

    if (this.activeRepoId === path) {
      const remaining = Array.from(newMap.keys());
      this.activeRepoId = remaining.length > 0 ? remaining[remaining.length - 1] : null;
    }
    this.persist();
  }

  switchTo(path: string) {
    if (this.repos.has(path)) {
      this.activeRepoId = path;
      this.persist();
    }
  }

  /** Save open repo paths + active to localStorage */
  persist() {
    const data = {
      paths: Array.from(this.repos.keys()),
      active: this.activeRepoId,
    };
    localStorage.setItem("gitferrum-repos", JSON.stringify(data));
  }

  /** Get saved repo paths from previous session */
  static getSavedSession(): { paths: string[]; active: string | null } {
    try {
      const raw = localStorage.getItem("gitferrum-repos");
      if (!raw) return { paths: [], active: null };
      const data = JSON.parse(raw);
      return {
        paths: Array.isArray(data.paths) ? data.paths : [],
        active: typeof data.active === "string" ? data.active : null,
      };
    } catch {
      return { paths: [], active: null };
    }
  }
}

export const repoStore = new MultiRepoStore();
