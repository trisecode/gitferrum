import type { DiffLine, FileDiff } from "$lib/types";

/** A line of a hunk together with its index inside the hunk. */
export interface IndexedLine {
  line: DiffLine;
  index: number;
}

/** One row of the side-by-side view: old file on the left, new on the right. */
export interface SplitRow {
  left: IndexedLine | null;
  right: IndexedLine | null;
}

/**
 * Pair a hunk's lines for the side-by-side view. Context lines appear on both
 * sides; a run of removals followed by additions is laid out row by row, the
 * shorter side padded with empty cells.
 */
export function toSplitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  let removed: IndexedLine[] = [];
  let added: IndexedLine[] = [];

  const flush = () => {
    const n = Math.max(removed.length, added.length);
    for (let i = 0; i < n; i++) {
      rows.push({ left: removed[i] ?? null, right: added[i] ?? null });
    }
    removed = [];
    added = [];
  };

  lines.forEach((line, index) => {
    if (line.kind === "remove") {
      // A removal after additions starts a new change block.
      if (added.length > 0) flush();
      removed.push({ line, index });
    } else if (line.kind === "add") {
      added.push({ line, index });
    } else {
      flush();
      rows.push({ left: { line, index }, right: { line, index } });
    }
  });
  flush();
  return rows;
}

/** Indices of changed (+/-) lines between `from` and `to`, inclusive. */
export function changedLinesBetween(lines: DiffLine[], from: number, to: number): number[] {
  const [a, b] = from <= to ? [from, to] : [to, from];
  const out: number[] = [];
  for (let i = a; i <= b; i++) {
    if (lines[i] && lines[i].kind !== "context") out.push(i);
  }
  return out;
}

/** Hunk/line staging is offered only for modified text files. */
export function supportsPartialStaging(file: FileDiff): boolean {
  return file.status === "modified" && !file.is_binary;
}

/** Display text of a line: drop the CR of CRLF files. */
export function displayContent(content: string): string {
  return content.endsWith("\r") ? content.slice(0, -1) : content;
}

/** Total number of diff lines across files, to decide whether to truncate. */
export function countLines(files: FileDiff[]): number {
  let n = 0;
  for (const f of files) for (const h of f.hunks) n += h.lines.length;
  return n;
}
