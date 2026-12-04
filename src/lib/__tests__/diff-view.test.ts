import { describe, it, expect } from "vitest";
import type { DiffLine, FileDiff } from "$lib/types";
import {
  toSplitRows,
  changedLinesBetween,
  supportsPartialStaging,
  displayContent,
} from "$lib/utils/diff-view";

const ctx = (c: string): DiffLine => ({ kind: "context", content: c, old_line_no: 1, new_line_no: 1, no_eol: false });
const add = (c: string): DiffLine => ({ kind: "add", content: c, old_line_no: null, new_line_no: 1, no_eol: false });
const del = (c: string): DiffLine => ({ kind: "remove", content: c, old_line_no: 1, new_line_no: null, no_eol: false });

describe("toSplitRows", () => {
  it("shows context on both sides", () => {
    const rows = toSplitRows([ctx("a")]);
    expect(rows).toHaveLength(1);
    expect(rows[0].left?.line.content).toBe("a");
    expect(rows[0].right?.line.content).toBe("a");
  });

  it("pairs removals with following additions and pads the shorter side", () => {
    const rows = toSplitRows([ctx("a"), del("b"), del("c"), add("B"), ctx("d")]);
    expect(rows.map((r) => [r.left?.line.content ?? null, r.right?.line.content ?? null])).toEqual([
      ["a", "a"],
      ["b", "B"],
      ["c", null],
      ["d", "d"],
    ]);
  });

  it("keeps hunk indices for selection", () => {
    const rows = toSplitRows([del("x"), add("y")]);
    expect(rows[0].left?.index).toBe(0);
    expect(rows[0].right?.index).toBe(1);
  });

  it("starts a new block when a removal follows additions", () => {
    const rows = toSplitRows([add("n1"), del("o1")]);
    expect(rows).toEqual([
      { left: null, right: { line: add("n1"), index: 0 } },
      { left: { line: del("o1"), index: 1 }, right: null },
    ]);
  });
});

describe("changedLinesBetween", () => {
  const lines = [ctx("a"), del("b"), add("c"), ctx("d"), add("e")];

  it("returns only changed lines in the range, in either direction", () => {
    expect(changedLinesBetween(lines, 0, 4)).toEqual([1, 2, 4]);
    expect(changedLinesBetween(lines, 4, 1)).toEqual([1, 2, 4]);
    expect(changedLinesBetween(lines, 3, 3)).toEqual([]);
  });
});

describe("supportsPartialStaging", () => {
  const file = (status: FileDiff["status"], is_binary = false): FileDiff => ({
    path: "f",
    old_path: null,
    status,
    hunks: [],
    is_binary,
  });

  it("only allows modified text files", () => {
    expect(supportsPartialStaging(file("modified"))).toBe(true);
    expect(supportsPartialStaging(file("added"))).toBe(false);
    expect(supportsPartialStaging(file("deleted"))).toBe(false);
    expect(supportsPartialStaging(file("modified", true))).toBe(false);
  });
});

describe("displayContent", () => {
  it("strips the CR of CRLF lines only", () => {
    expect(displayContent("abc\r")).toBe("abc");
    expect(displayContent("abc")).toBe("abc");
  });
});
