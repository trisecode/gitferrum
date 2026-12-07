import { repoStore } from "$lib/stores/repo.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { flowInit, flowStart, flowFinish } from "$lib/services/git";
import { refreshRepo, refreshRepoExtras } from "$lib/services/repo-actions";
import type { FlowConfig, FlowKind } from "$lib/types";

/** A Git Flow error in the user's words. */
export function flowError(e: unknown, config?: FlowConfig): string {
  const s = String(e);
  const t = i18n.t;
  if (s.includes("flow-dirty")) return t.flowErrDirty;
  if (s.includes("flow-merge-in-progress")) return t.flowErrMerge;
  if (s.includes("flow-exists")) return t.flowErrExists;
  if (s.includes("flow-bad-name")) return t.flowErrName;
  if (s.includes("flow-bad-branches")) return t.flowErrBranches;
  if (s.includes("flow-bad-prefixes")) return t.flowErrPrefixes;
  if (s.includes("flow-no-main")) return t.flowErrNoMain(config?.main ?? "main");
  return s;
}

/** Save the settings. Throws a message for the dialog. */
export async function setUpFlow(config: FlowConfig): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  try {
    await flowInit(repo.repoPath, config);
  } catch (e) {
    throw new Error(flowError(e, config));
  }
  await refreshRepo();
  await refreshRepoExtras(repo);
  toastStore.success(i18n.t.flowSetupDone);
}

/** Start a branch and check it out. Throws a message for the dialog. */
export async function startFlow(kind: FlowKind, name: string): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  let branch: string;
  try {
    branch = await flowStart(repo.repoPath, kind, name);
  } catch (e) {
    throw new Error(flowError(e));
  }
  await refreshRepo();
  toastStore.success(i18n.t.flowStarted(branch));
}

/**
 * Finish a branch. On conflicts the user resolves them and commits; the
 * finish is remembered so it can be run again to do the rest.
 * Throws a message for the dialog.
 */
export async function finishFlow(branch: string, tagMessage: string | null, keep: boolean): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  let result;
  try {
    result = await flowFinish(repo.repoPath, branch, tagMessage, keep);
  } catch (e) {
    throw new Error(flowError(e));
  }
  if (result.conflict) {
    repo.flowPaused = branch;
    await refreshRepo();
    // Straight to the conflicted files.
    uiStore.detailPaneOpen = false;
    uiStore.changesPanelOpen = true;
    toastStore.error(i18n.t.flowConflict(branch, result.stopped_on ?? ""));
    return;
  }
  repo.flowPaused = null;
  await refreshRepo();
  toastStore.success(result.tag ? i18n.t.flowFinishedTag(branch, result.tag) : i18n.t.flowFinished(branch));
}

export function openFlowFinish(branch: string): void {
  uiStore.flowDialog = { mode: "finish", branch };
}
