/**
 * Drag a branch onto another (sidebar or graph labels) and pick what to do:
 * merge, rebase, fast-forward or push. `dropOptions` is pure so the rules can
 * be unit-tested; `runDrop` carries the chosen option out.
 */
import type { RefKind } from "$lib/types";
import { fastForward, gitAction, mergeBranch, rebaseOnto } from "$lib/services/git";
import { executePush, handleOperationResult, refreshRepo } from "$lib/services/repo-actions";
import { repoStore } from "$lib/stores/repo.svelte";
import { uiStore } from "$lib/stores/ui.svelte";
import { toastStore } from "$lib/stores/toast.svelte";
import { i18n } from "$lib/stores/i18n.svelte";

export interface DragRef {
  name: string;
  kind: RefKind;
}

export type DropAction = "merge" | "rebase" | "fast-forward" | "push";

export interface DropOption {
  action: DropAction;
  /** Branch that changes. */
  branch: string;
  /** What it is merged with, rebased onto, moved to or pushed to. */
  other: string;
}

const MIME = "application/x-gitferrum-ref";

/** Remote name of a remote-tracking branch ("origin/feat/x" → "origin"). */
export function remoteOf(remoteBranch: string): string {
  return remoteBranch.split("/")[0];
}

/** What dropping `source` on `target` can do. */
export function dropOptions(source: DragRef, target: DragRef): DropOption[] {
  if (source.name === target.name && source.kind === target.kind) return [];
  if (source.kind === "tag" || target.kind === "tag") return [];

  if (target.kind === "localbranch") {
    const options: DropOption[] = [{ action: "merge", branch: target.name, other: source.name }];
    if (source.kind === "localbranch") {
      options.push({ action: "rebase", branch: source.name, other: target.name });
    }
    options.push({ action: "fast-forward", branch: target.name, other: source.name });
    return options;
  }

  // Onto a remote-tracking branch: only a local branch has something to do.
  if (source.kind !== "localbranch") return [];
  return [
    { action: "push", branch: source.name, other: remoteOf(target.name) },
    { action: "rebase", branch: source.name, other: target.name },
  ];
}

export function dropLabel(o: DropOption): string {
  switch (o.action) {
    case "merge":
      return i18n.t.dropMerge(o.other, o.branch);
    case "rebase":
      return i18n.t.dropRebase(o.branch, o.other);
    case "fast-forward":
      return i18n.t.dropFastForward(o.branch, o.other);
    case "push":
      return i18n.t.dropPush(o.branch, o.other);
  }
}

// ─── DOM drag and drop ───

export function startRefDrag(e: DragEvent, ref: DragRef): void {
  if (!e.dataTransfer) return;
  e.dataTransfer.setData(MIME, JSON.stringify(ref));
  e.dataTransfer.setData("text/plain", ref.name);
  e.dataTransfer.effectAllowed = "move";
}

/** Accept the drag if it carries a ref (call from `ondragover`). */
export function allowRefDrop(e: DragEvent): boolean {
  if (!e.dataTransfer?.types.includes(MIME)) return false;
  e.preventDefault();
  e.dataTransfer.dropEffect = "move";
  return true;
}

/** Handle a drop: open the menu of what the drop can do. */
export function dropRef(e: DragEvent, target: DragRef): void {
  const raw = e.dataTransfer?.getData(MIME);
  if (!raw) return;
  e.preventDefault();
  let source: DragRef;
  try {
    source = JSON.parse(raw);
  } catch {
    return;
  }
  const options = dropOptions(source, target);
  if (options.length === 0) return;
  uiStore.branchDrop = { x: e.clientX, y: e.clientY, source, target, options };
}

// ─── Running an option ───

async function checkout(repoPath: string, branch: string): Promise<void> {
  if (repoStore.activeRepo?.currentBranch === branch) return;
  await gitAction(repoPath, "checkout", { branch });
}

export async function runDrop(o: DropOption): Promise<void> {
  const repo = repoStore.activeRepo;
  if (!repo) return;
  const path = repo.repoPath;
  try {
    switch (o.action) {
      case "merge": {
        await checkout(path, o.branch);
        const result = await mergeBranch(path, o.other);
        await refreshRepo();
        if (result.has_conflicts) {
          uiStore.mergeConflict = { files: result.conflict_files, repoPath: path };
        } else {
          toastStore.success(i18n.t.mergeStarted(o.other));
        }
        break;
      }
      case "rebase": {
        await checkout(path, o.branch);
        const result = await rebaseOnto(path, o.other);
        await handleOperationResult(result, i18n.t.rebaseCompleted);
        break;
      }
      case "fast-forward":
        await fastForward(path, o.branch, o.other);
        await refreshRepo();
        toastStore.success(i18n.t.fastForwarded(o.branch, o.other));
        break;
      case "push":
        await executePush(o.other, o.branch, true);
        break;
    }
  } catch (e) {
    toastStore.error(String(e));
    await refreshRepo();
  }
}
