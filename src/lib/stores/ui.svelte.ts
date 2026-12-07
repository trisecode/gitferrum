import type { PullMode } from "$lib/types";

export type DiffMode = "unified" | "split";

const PULL_MODES: PullMode[] = ["merge", "rebase", "ff-only"];
export const AUTO_FETCH_OPTIONS = [0, 5, 10, 30] as const;

const DEFAULT_RIGHT_WIDTH = 320;
export const MIN_RIGHT_WIDTH = 280;

function savedNumber(key: string, fallback: number): number {
  const v = Number(localStorage.getItem(key));
  return Number.isFinite(v) && v > 0 ? v : fallback;
}

class UIStore {
  /** Width of the right-hand panel (changes / details), in px. */
  rightPanelWidth = $state(savedNumber("gitferrum-right-width", DEFAULT_RIGHT_WIDTH));
  diffMode = $state<DiffMode>(
    localStorage.getItem("gitferrum-diff-mode") === "split" ? "split" : "unified",
  );

  /** Diff lines compared ignoring whitespace (`git diff -w`). */
  ignoreWhitespace = $state(localStorage.getItem("gitferrum-ignore-ws") === "1");
  /** Highlight the changed words inside changed lines. */
  wordDiff = $state(localStorage.getItem("gitferrum-word-diff") !== "0");
  /** Photos from Gravatar / GitHub; off by default (sends a hash of each email). */
  showAvatars = $state(localStorage.getItem("gitferrum-avatars") === "1");

  /** External diff / merge tool ("" = git's diff.tool / merge.tool). */
  diffTool = $state(localStorage.getItem("gitferrum-diff-tool") ?? "");
  mergeTool = $state(localStorage.getItem("gitferrum-merge-tool") ?? "");
  /** External terminal app ("" = the system's default). */
  terminalApp = $state(localStorage.getItem("gitferrum-terminal-app") ?? "");
  /** Editor files open in ("" = the system's app for each file). */
  editorApp = $state(localStorage.getItem("gitferrum-editor-app") ?? "");
  /** Shell of the integrated terminal ("" = $SHELL). */
  terminalShell = $state(localStorage.getItem("gitferrum-terminal-shell") ?? "");
  /** Integrated terminal panel under the graph. */
  terminalOpen = $state(false);
  terminalHeight = $state(savedNumber("gitferrum-terminal-height", 240));

  /** How Pull integrates the upstream branch. */
  pullMode = $state<PullMode>(
    PULL_MODES.find((m) => m === localStorage.getItem("gitferrum-pull-mode")) ?? "merge",
  );
  /** Minutes between background fetches; 0 turns it off. */
  autoFetchMinutes = $state<number>(
    AUTO_FETCH_OPTIONS.find((n) => n === Number(localStorage.getItem("gitferrum-auto-fetch"))) ?? 0,
  );
  remotesDialogOpen = $state(false);
  /** Confirmation before undoing commits that are already on a remote. */
  undoPushedConfirm = $state(false);
  createPullRequestOpen = $state(false);
  /** Ask the graph to scroll to and select a commit. */
  revealRequest = $state<{ oid: string; seq: number } | null>(null);

  sidebarCollapsed = $state(false);
  detailPaneOpen = $state(false);
  changesPanelOpen = $state(true);
  commitDialogOpen = $state(false);
  cloneDialogOpen = $state(false);
  initDialogOpen = $state(false);
  cleanupBranchesOpen = $state(false);
  launchpadOpen = $state(false);
  /** Git Flow dialog: set up, start a branch, or finish one. */
  flowDialog = $state<{ mode: "init" } | { mode: "start"; kind: import("$lib/types").FlowKind } | { mode: "finish"; branch: string } | null>(null);
  pushConfirm = $state<{ branch: string; remote: string } | null>(null);
  settingsOpen = $state(false);
  /** Generic confirmation (worktree / submodule removal…). */
  confirmAction = $state<{
    title: string;
    message: string;
    confirmLabel: string;
    run: () => Promise<void>;
    /** Called when the user dismisses the dialog instead. */
    cancel?: () => void;
  } | null>(null);
  applyPatchOpen = $state(false);
  /** Stash dialog; `paths` are the files selected in the Changes panel. */
  stashDialog = $state<{ paths: string[] } | null>(null);
  /** Branch-from-stash name prompt. */
  stashBranchFor = $state<import("$lib/types").StashEntry | null>(null);
  /** New-worktree dialog; `start` pre-fills the branch or commit. */
  addWorktree = $state<{ start: string } | null>(null);
  /** Fix up an older commit with the staged changes. */
  fixupDialog = $state<{ oid: string; shortOid: string; subject: string } | null>(null);
  /** A commit a Git hook refused: what it printed, and how to retry without hooks. */
  hookFailure = $state<{ output: string; amend: boolean; skip: () => Promise<void> } | null>(null);
  /** The palette lists only the repository's files, to edit one. */
  paletteFiles = $state(false);
  newFileOpen = $state(false);
  addSubmoduleOpen = $state(false);
  lfsTrackOpen = $state(false);
  reflogOpen = $state(false);
  /** Tab the settings dialog opens on, then cleared. */
  settingsTab = $state<"general" | "git" | "tools" | "ai" | "shortcuts" | "profiles" | "ssh" | "integrations" | "about" | null>(null);
  mergeConflict = $state<{ files: string[]; repoPath: string } | null>(null);
  createTag = $state<{ commit: string; shortOid: string } | null>(null);
  /** Create-branch dialog: start point (commit oid, or "" for HEAD). */
  createBranch = $state<{ startPoint: string; label: string; name?: string } | null>(null);
  resetConfirm = $state<{ commit: string; shortOid: string; mode: string } | null>(null);
  mergeDialogOpen = $state<{ preselectedBranch?: string } | null>(null);
  deleteBranchConfirm = $state<{ name: string; force: boolean } | null>(null);
  deleteRemoteBranchConfirm = $state<{ fullName: string; remote: string; branch: string } | null>(null);
  discardFileConfirm = $state<{ paths: string[]; untrackedPaths: string[] } | null>(null);
  discardAllConfirm = $state(false);
  searchOpen = $state(false);
  /** Text a `code:` search looks for: the diff highlights it. */
  codeSearch = $state<string | null>(null);
  /** Interactive rebase from `base`; `preset` pre-selects actions (e.g. squash). */
  rebaseDialog = $state<{
    base: string;
    shortBase: string;
    preset?: Record<string, import("$lib/types").RebaseAction>;
  } | null>(null);
  /** Confirmation for rebasing the current branch onto `target`. */
  rebaseOntoConfirm = $state<{ target: string } | null>(null);
  /** Menu shown after dropping one branch on another. */
  branchDrop = $state<{
    x: number;
    y: number;
    source: import("$lib/services/branch-drop").DragRef;
    target: import("$lib/services/branch-drop").DragRef;
    options: import("$lib/services/branch-drop").DropOption[];
  } | null>(null);
  /** Command palette (Cmd+K). */
  paletteOpen = $state(false);
  /** Graph filter bar. */
  filterBarOpen = $state(false);
  /** Bumped to ask the search box to take focus again. */
  searchFocusRequest = $state(0);

  revealCommit(oid: string) {
    this.revealRequest = { oid, seq: (this.revealRequest?.seq ?? 0) + 1 };
  }

  openSearch() {
    this.searchOpen = true;
    this.searchFocusRequest++;
  }

  setRightPanelWidth(px: number) {
    const max = Math.max(MIN_RIGHT_WIDTH, window.innerWidth * 0.7);
    this.rightPanelWidth = Math.round(Math.min(max, Math.max(MIN_RIGHT_WIDTH, px)));
    localStorage.setItem("gitferrum-right-width", String(this.rightPanelWidth));
  }

  setDiffMode(mode: DiffMode) {
    this.diffMode = mode;
    localStorage.setItem("gitferrum-diff-mode", mode);
  }

  setIgnoreWhitespace(on: boolean) {
    this.ignoreWhitespace = on;
    localStorage.setItem("gitferrum-ignore-ws", on ? "1" : "0");
  }

  setWordDiff(on: boolean) {
    this.wordDiff = on;
    localStorage.setItem("gitferrum-word-diff", on ? "1" : "0");
  }

  setShowAvatars(on: boolean) {
    this.showAvatars = on;
    localStorage.setItem("gitferrum-avatars", on ? "1" : "0");
  }

  /** Persist one of the tool settings. */
  setTool(key: "diffTool" | "mergeTool" | "terminalApp" | "terminalShell" | "editorApp", value: string) {
    this[key] = value;
    const names = { diffTool: "diff-tool", mergeTool: "merge-tool", terminalApp: "terminal-app", terminalShell: "terminal-shell", editorApp: "editor-app" };
    localStorage.setItem(`gitferrum-${names[key]}`, value);
  }

  setTerminalHeight(px: number) {
    const max = Math.max(120, window.innerHeight * 0.7);
    this.terminalHeight = Math.round(Math.min(max, Math.max(120, px)));
    localStorage.setItem("gitferrum-terminal-height", String(this.terminalHeight));
  }

  setPullMode(mode: PullMode) {
    this.pullMode = mode;
    localStorage.setItem("gitferrum-pull-mode", mode);
  }

  setAutoFetch(minutes: number) {
    this.autoFetchMinutes = minutes;
    localStorage.setItem("gitferrum-auto-fetch", String(minutes));
  }

  toggleSidebar() {
    this.sidebarCollapsed = !this.sidebarCollapsed;
  }

  openDetailPane() {
    this.detailPaneOpen = true;
  }

  closeDetailPane() {
    this.detailPaneOpen = false;
  }

  toggleCommitDialog() {
    this.commitDialogOpen = !this.commitDialogOpen;
  }
}

export const uiStore = new UIStore();
