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

// ─── Word diff ───

/** `[start, end)` character offsets inside a line. */
export type Range = [number, number];

/** Words, runs of whitespace and single punctuation marks. */
const TOKEN = /[\p{L}\p{N}_]+|\s+|[^\p{L}\p{N}_\s]/gu;

/** Above this many token pairs the comparison is skipped (very long lines). */
const MAX_CELLS = 250_000;

/**
 * The words that changed between two versions of a line: ranges in the old
 * text and in the new one. Null when the lines have too little in common for
 * a word-level view to help (then the whole line is the change).
 */
export function wordDiff(a: string, b: string): { old: Range[]; new: Range[] } | null {
  if (a === b) return null;
  const ta = a.match(TOKEN) ?? [];
  const tb = b.match(TOKEN) ?? [];
  const n = ta.length;
  const m = tb.length;
  if (n === 0 || m === 0 || n * m > MAX_CELLS) return null;

  // Longest common subsequence of tokens, filled from the end.
  const w = m + 1;
  const lcs = new Uint32Array((n + 1) * w);
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      lcs[i * w + j] = ta[i] === tb[j] ? lcs[(i + 1) * w + j + 1] + 1 : Math.max(lcs[(i + 1) * w + j], lcs[i * w + j + 1]);
    }
  }

  const keepA = new Array<boolean>(n).fill(false);
  const keepB = new Array<boolean>(m).fill(false);
  let common = 0;
  for (let i = 0, j = 0; i < n && j < m; ) {
    if (ta[i] === tb[j]) {
      keepA[i++] = true;
      keepB[j++] = true;
      common += ta[i - 1].trim() ? ta[i - 1].length : 0;
    } else if (lcs[(i + 1) * w + j] >= lcs[i * w + j + 1]) i++;
    else j++;
  }
  // Mostly rewritten: highlighting nearly every word is just noise.
  const visible = (s: string) => s.replace(/\s+/g, "").length;
  if (common < 0.3 * Math.max(visible(a), visible(b))) return null;

  return { old: ranges(ta, keepA), new: ranges(tb, keepB) };
}

/** Ranges of the tokens not kept; a whitespace gap between two changes joins them. */
function ranges(tokens: string[], keep: boolean[]): Range[] {
  const out: Range[] = [];
  let pos = 0;
  tokens.forEach((t, i) => {
    const end = pos + t.length;
    if (!keep[i]) {
      const last = out[out.length - 1];
      if (last && last[1] === pos) last[1] = end;
      else out.push([pos, end]);
    } else if (!t.trim() && out.length && out[out.length - 1][1] === pos && i + 1 < tokens.length && !keep[i + 1]) {
      out[out.length - 1][1] = end;
    }
    pos = end;
  });
  return out;
}

/**
 * Changed words per line of a hunk (by index), pairing each removed line
 * with the added line at the same place in its change block.
 */
export function hunkWordDiff(lines: DiffLine[]): Map<number, Range[]> {
  const out = new Map<number, Range[]>();
  for (const row of toSplitRows(lines)) {
    if (!row.left || !row.right || row.left.line.kind !== "remove" || row.right.line.kind !== "add") continue;
    const d = wordDiff(displayContent(row.left.line.content), displayContent(row.right.line.content));
    if (!d) continue;
    if (d.old.length) out.set(row.left.index, d.old);
    if (d.new.length) out.set(row.right.index, d.new);
  }
  return out;
}

/** Split text segments (e.g. syntax tokens) at range edges, flagging the parts inside a range. */
export function markRanges<T extends { content: string }>(segments: T[], marks: Range[]): (T & { mark: boolean })[] {
  return splitAt(segments, marks).map(([seg, inside]) => ({ ...seg, mark: inside }));
}

/** Like markRanges, flagging the parts inside `hits` as `hit` (other fields, `mark` included, kept). */
export function markHits<T extends { content: string }>(segments: T[], hits: Range[]): (T & { hit: boolean })[] {
  return splitAt(segments, hits).map(([seg, inside]) => ({ ...seg, hit: inside }));
}

/** Cut segments at the ranges' edges: each piece, and whether it lies in a range. */
function splitAt<T extends { content: string }>(segments: T[], marks: Range[]): [T, boolean][] {
  const out: [T, boolean][] = [];
  let pos = 0;
  for (const seg of segments) {
    const start = pos;
    const end = pos + seg.content.length;
    let cut = start;
    for (const [a, b] of marks) {
      if (b <= cut || a >= end) continue;
      if (a > cut) out.push([{ ...seg, content: seg.content.slice(cut - start, a - start) }, false]);
      const to = Math.min(b, end);
      out.push([{ ...seg, content: seg.content.slice(Math.max(a, cut) - start, to - start) }, true]);
      cut = to;
    }
    if (cut < end) out.push([{ ...seg, content: seg.content.slice(cut - start) }, false]);
    pos = end;
  }
  return out;
}

/** Where `needle` occurs in `text`, ignoring case (empty needle: nowhere). */
export function findHits(text: string, needle: string): Range[] {
  if (!needle) return [];
  const hay = text.toLowerCase();
  const n = needle.toLowerCase();
  const out: Range[] = [];
  for (let i = hay.indexOf(n); i !== -1; i = hay.indexOf(n, i + n.length)) out.push([i, i + n.length]);
  return out;
}


// ─── Images ───

const IMAGE_TYPES: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  bmp: "image/bmp",
  ico: "image/x-icon",
  avif: "image/avif",
  svg: "image/svg+xml",
};

/** MIME type of an image the webview can show, by extension; null otherwise. */
export function imageType(path: string): string | null {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return IMAGE_TYPES[ext] ?? null;
}

/** Where a diff's files come from: a commit, or one side of the working copy. */
export type DiffSource =
  | { kind: "commit"; commit: string }
  | { kind: "compare"; from: string; to: string }
  | { kind: "staged" | "unstaged" | "untracked" };

/** A version of a file: `rev` null = working tree, "" = index, else a commit. */
export interface FileVersion {
  rev: string | null;
  path: string;
}

/** The two versions an image diff compares (null where the file does not exist). */
export function imageSides(file: FileDiff, source: DiffSource): { before: FileVersion | null; after: FileVersion | null } {
  const oldPath = file.old_path ?? file.path;
  const added = file.status === "added";
  const deleted = file.status === "deleted";
  let before: FileVersion | null;
  let after: FileVersion | null;
  switch (source.kind) {
    case "commit":
      before = { rev: `${source.commit}^1`, path: oldPath };
      after = { rev: source.commit, path: file.path };
      break;
    case "compare":
      before = { rev: source.from, path: oldPath };
      after = { rev: source.to, path: file.path };
      break;
    case "staged":
      before = { rev: "HEAD", path: oldPath };
      after = { rev: "", path: file.path };
      break;
    case "unstaged":
      before = { rev: "", path: oldPath };
      after = { rev: null, path: file.path };
      break;
    case "untracked":
      before = null;
      after = { rev: null, path: file.path };
      break;
  }
  return { before: added ? null : before, after: deleted ? null : after };
}
