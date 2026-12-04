export type DiffMode = "unified" | "split";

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

  sidebarCollapsed = $state(false);
  detailPaneOpen = $state(false);
  changesPanelOpen = $state(true);
  commitDialogOpen = $state(false);
  cloneDialogOpen = $state(false);
  pushConfirm = $state<{ branch: string; remote: string } | null>(null);
  settingsOpen = $state(false);
  mergeConflict = $state<{ files: string[]; repoPath: string } | null>(null);
  createTag = $state<{ commit: string; shortOid: string } | null>(null);
  resetConfirm = $state<{ commit: string; shortOid: string; mode: string } | null>(null);
  mergeDialogOpen = $state<{ preselectedBranch?: string } | null>(null);
  deleteBranchConfirm = $state<{ name: string; force: boolean } | null>(null);
  deleteRemoteBranchConfirm = $state<{ fullName: string; remote: string; branch: string } | null>(null);
  discardFileConfirm = $state<{ paths: string[]; untrackedPaths: string[] } | null>(null);
  discardAllConfirm = $state(false);
  searchOpen = $state(false);
  /** Interactive rebase dialog: rewrite the commits after `base`. */
  rebaseDialog = $state<{ base: string; shortBase: string } | null>(null);
  /** Confirmation for rebasing the current branch onto `target`. */
  rebaseOntoConfirm = $state<{ target: string } | null>(null);
  /** Bumped to ask the search box to take focus again. */
  searchFocusRequest = $state(0);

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
