import { repoStore } from "$lib/stores/repo.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";
import { applyFixups, fixupCommit } from "$lib/services/git";
import { errorMessage } from "$lib/services/network";
import { handleOperationResult, refreshRepo } from "$lib/services/repo-actions";

/** A readable message for what the fixup commands refuse. */
export function fixupError(e: unknown): string {
  const msg = errorMessage(e);
  const t = i18n.t;
  if (msg.includes("nothing-staged")) return t.fixupNothingStaged;
  if (msg.includes("not-on-branch")) return t.fixupNotOnBranch;
  if (msg.includes("merges-in-range")) return t.fixupMerges;
  if (msg.includes("no-fixups")) return t.fixupNone;
  if (msg.includes("operation-in-progress")) return t.fixupBusy;
  return msg;
}

/** Commit the staged changes as a fixup of `target`; with `apply`, fold it in now. */
export async function fixupAction(target: string, apply: boolean): Promise<boolean> {
  const repo = repoStore.activeRepo;
  if (!repo) return false;
  try {
    const result = await fixupCommit(repo.repoPath, target, apply);
    if (apply) await handleOperationResult(result, i18n.t.fixupApplied(1));
    else {
      await refreshRepo();
      toastStore.success(i18n.t.fixupCreated);
    }
    return true;
  } catch (e) {
    toastStore.error(fixupError(e));
    await refreshRepo();
    return false;
  }
}

/** Fold every pending fixup into its commit. */
export async function applyFixupsAction(): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  const n = repo.fixups.length;
  try {
    const result = await applyFixups(repo.repoPath);
    await handleOperationResult(result, i18n.t.fixupApplied(n));
  } catch (e) {
    toastStore.error(fixupError(e));
    await refreshRepo();
  }
}
