import type { CommitNode, RebaseAction } from "$lib/types";

/** Add or remove a commit from the multi-selection. */
export function toggleSelected(list: string[], oid: string): string[] {
  return list.includes(oid) ? list.filter((o) => o !== oid) : [...list, oid];
}

/** Every loaded commit between two rows (inclusive), in graph order. */
export function rangeSelect(nodes: CommitNode[], fromOid: string, toOid: string): string[] {
  const a = nodes.findIndex((n) => n.oid === fromOid);
  const b = nodes.findIndex((n) => n.oid === toOid);
  if (a < 0 || b < 0) return b >= 0 ? [toOid] : [];
  const [lo, hi] = a <= b ? [a, b] : [b, a];
  return nodes.slice(lo, hi + 1).map((n) => n.oid);
}

/** The selected commits, newest first (graph order). */
export function selectedNodes(nodes: CommitNode[], oids: string[]): CommitNode[] {
  const set = new Set(oids);
  return nodes.filter((n) => set.has(n.oid));
}

/** Oids to cherry-pick: oldest first, so each applies on top of the last. */
export function pickOrder(selected: CommitNode[]): string[] {
  return [...selected].reverse().map((n) => n.oid);
}

/** Oids to revert: newest first, undoing later changes before earlier ones. */
export function revertOrder(selected: CommitNode[]): string[] {
  return selected.map((n) => n.oid);
}

/**
 * An interactive rebase that squashes the selection into its oldest commit,
 * or null if that is not possible: the commits must follow each other on one
 * line of first parents, contain no merge, and the oldest needs a parent.
 */
export function squashPlan(
  selected: CommitNode[],
): { base: string; shortBase: string; preset: Record<string, RebaseAction> } | null {
  if (selected.length < 2) return null;
  for (let i = 0; i < selected.length; i++) {
    const n = selected[i];
    if (n.parents.length !== 1) return null;
    if (i + 1 < selected.length && n.parents[0] !== selected[i + 1].oid) return null;
  }
  const oldest = selected[selected.length - 1];
  const base = oldest.parents[0];
  const preset: Record<string, RebaseAction> = {};
  for (const n of selected.slice(0, -1)) preset[n.oid] = "squash";
  preset[oldest.oid] = "pick";
  return { base, shortBase: base.slice(0, 7), preset };
}
