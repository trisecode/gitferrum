import { repoStore } from "$lib/stores/repo.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { openDifftool, runMergetool, openExternalTerminal, type DiffToolTarget } from "$lib/services/git";
import { errorMessage } from "$lib/services/network";
import type { FileDiff } from "$lib/types";
import type { DiffSource } from "$lib/utils/diff-view";

/** Presets offered in Settings; "" uses git's own configuration. */
export const DIFF_TOOLS: { id: string; label: string }[] = [
  { id: "", label: "git config" },
  { id: "gitferrum-vscode", label: "VS Code" },
  { id: "opendiff", label: "FileMerge (opendiff)" },
  { id: "bc", label: "Beyond Compare" },
  { id: "kdiff3", label: "KDiff3" },
  { id: "meld", label: "Meld" },
  { id: "p4merge", label: "P4Merge" },
  { id: "smerge", label: "Sublime Merge" },
];

/** Backend error codes that mean "no tool chosen yet". */
function toolError(e: unknown): string {
  const msg = errorMessage(e);
  if (msg.includes("no-diff-tool")) return i18n.t.noDiffTool;
  if (msg.includes("no-merge-tool")) return i18n.t.noMergeTool;
  return msg;
}

function openToolSettings() {
  uiStore.settingsTab = "tools";
  uiStore.settingsOpen = true;
}

/** Whether a file of this diff can be opened in an external diff tool. */
export function canOpenDiffTool(source: DiffSource | null): boolean {
  return !!source && source.kind !== "untracked";
}

export async function openInDiffTool(file: FileDiff, source: DiffSource): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo || source.kind === "untracked") return;
  try {
    const target: DiffToolTarget = source.kind === "commit" || source.kind === "compare" ? source : { kind: source.kind };
    await openDifftool(repo.repoPath, target, file.path, file.old_path ?? null, uiStore.diffTool);
  } catch (e) {
    const msg = toolError(e);
    toastStore.error(msg);
    if (msg === i18n.t.noDiffTool) openToolSettings();
  }
}

/**
 * Resolve a conflict in the external merge tool. Resolves to true when the
 * file is no longer conflicted afterwards.
 */
export async function resolveInMergeTool(path: string): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    const resolved = await runMergetool(repo.repoPath, path, uiStore.mergeTool);
    if (!resolved) toastStore.show(i18n.t.mergeToolUnresolved(path));
    return resolved;
  } catch (e) {
    const msg = toolError(e);
    toastStore.error(msg);
    if (msg === i18n.t.noMergeTool) openToolSettings();
    return false;
  }
}

export async function openRepoInTerminal(path = repoStore.activeRepo?.repoPath): Promise<void> {
  if (!path) return;
  try {
    await openExternalTerminal(path, uiStore.terminalApp);
  } catch (e) {
    toastStore.error(errorMessage(e));
  }
}
