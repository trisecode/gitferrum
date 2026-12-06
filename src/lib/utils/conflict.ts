import type { ConflictChoice, ConflictSegment, RebaseAction, RebaseStep } from "$lib/types";

/** Lines a block contributes to the result for a given choice. */
export function linesForChoice(
  seg: Extract<ConflictSegment, { type: "conflict" }>,
  choice: ConflictChoice,
  proposal: string[] = [],
): string[] {
  switch (choice) {
    case "ai":
      return proposal;
    case "ours":
      return seg.ours;
    case "theirs":
      return seg.theirs;
    case "both":
      return [...seg.ours, ...seg.theirs];
    case "both-reversed":
      return [...seg.theirs, ...seg.ours];
  }
}

/**
 * Build the resolved file from the segments and one choice per conflict
 * block (in order; "ai" takes the block's lines from `proposals`).
 * Returns null while any block is still undecided.
 */
export function composeResolution(
  segments: ConflictSegment[],
  choices: (ConflictChoice | null)[],
  endsWithNewline: boolean,
  proposals: (string[] | undefined)[] = [],
): string | null {
  const out: string[] = [];
  let block = 0;
  for (const seg of segments) {
    if (seg.type === "common") {
      out.push(...seg.lines);
    } else {
      const k = block++;
      const choice = choices[k];
      if (!choice) return null;
      out.push(...linesForChoice(seg, choice, proposals[k]));
    }
  }
  if (out.length === 0) return "";
  return out.join("\n") + (endsWithNewline ? "\n" : "");
}

/** Number of conflict blocks in a file. */
export function conflictCount(segments: ConflictSegment[]): number {
  return segments.filter((s) => s.type === "conflict").length;
}

/** Whether text still contains conflict markers. */
export function hasConflictMarkers(text: string): boolean {
  return /^(<{7}|>{7})( |$)/m.test(text);
}

export type RebaseProblem = "first-squash" | "needs-message" | null;

/** Validate an interactive rebase plan before sending it to git. */
export function validateRebase(steps: RebaseStep[]): RebaseProblem {
  const first = steps.find((s) => s.action !== "drop");
  if (first && (first.action === "squash" || first.action === "fixup")) return "first-squash";
  if (steps.some((s) => s.action === "reword" && !s.message?.trim())) return "needs-message";
  return null;
}

/**
 * Squash groups in a rebase plan: each pick or reword with the squash /
 * fixup steps right after it (drops in between don't end a group). Only
 * groups that fold something in are listed, by the index of their head.
 */
export function squashGroups(steps: RebaseStep[]): { head: number; members: number[]; last: number }[] {
  const groups: { head: number; members: number[]; last: number }[] = [];
  let current: { head: number; members: number[]; last: number } | null = null;
  steps.forEach((s, i) => {
    if (s.action === "pick" || s.action === "reword" || s.action === "edit") {
      current = { head: i, members: [], last: i };
      groups.push(current);
    } else if ((s.action === "squash" || s.action === "fixup") && current) {
      current.members.push(i);
      current.last = i;
    }
  });
  return groups.filter((g) => g.members.length > 0);
}

export interface ReorderRisk {
  /** The commit this one now comes before, though it came after it. */
  before: string;
  /** Files both change. */
  files: string[];
}

/**
 * Rows moved above a commit they came after that changes the same files:
 * the moved commit may build on that one, and then it will not apply.
 * `order` is each row's position in the original history.
 */
export function reorderRisks(
  rows: { oid: string; action: RebaseAction; order: number; files: string[] }[],
): Map<string, ReorderRisk> {
  const risks = new Map<string, ReorderRisk>();
  const kept = rows.filter((r) => r.action !== "drop");
  kept.forEach((moved, i) => {
    for (const later of kept.slice(i + 1)) {
      if (later.order > moved.order) continue;
      const shared = moved.files.filter((f) => later.files.includes(f));
      if (shared.length > 0) {
        risks.set(moved.oid, { before: later.oid, files: shared });
        return;
      }
    }
  });
  return risks;
}

/** Move the item at `from` to position `to`, returning a new array. */
export function moveItem<T>(items: T[], from: number, to: number): T[] {
  if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return items;
  const copy = items.slice();
  const [item] = copy.splice(from, 1);
  copy.splice(to, 0, item);
  return copy;
}
