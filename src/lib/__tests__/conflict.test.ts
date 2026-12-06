import { describe, it, expect } from "vitest";
import type { ConflictSegment, RebaseStep } from "$lib/types";
import {
  composeResolution,
  conflictCount,
  hasConflictMarkers,
  validateRebase,
  moveItem,
} from "$lib/utils/conflict";

const segments: ConflictSegment[] = [
  { type: "common", lines: ["a"] },
  { type: "conflict", ours: ["OURS"], base: ["b"], theirs: ["THEIRS"] },
  { type: "common", lines: ["c"] },
  { type: "conflict", ours: ["o2"], base: [], theirs: ["t2"] },
];

describe("composeResolution", () => {
  it("is null while a block is undecided", () => {
    expect(composeResolution(segments, ["ours", null], true)).toBeNull();
  });

  it("joins common lines and chosen sides", () => {
    expect(composeResolution(segments, ["ours", "theirs"], true)).toBe("a\nOURS\nc\nt2\n");
    expect(composeResolution(segments, ["both", "both-reversed"], false)).toBe("a\nOURS\nTHEIRS\nc\nt2\no2");
  });

  it("takes the assistant's proposal for blocks set to ai", () => {
    expect(composeResolution(segments, ["ai", "ours"], true, [["MERGED", "lines"]])).toBe("a\nMERGED\nlines\nc\no2\n");
    // A proposal that removes the block.
    expect(composeResolution(segments, ["theirs", "ai"], true, [undefined, []])).toBe("a\nTHEIRS\nc\n");
  });

  it("returns an empty file when nothing is kept", () => {
    const only: ConflictSegment[] = [{ type: "conflict", ours: [], base: [], theirs: [] }];
    expect(composeResolution(only, ["ours"], true)).toBe("");
  });
});

describe("conflict helpers", () => {
  it("counts blocks", () => {
    expect(conflictCount(segments)).toBe(2);
  });

  it("detects leftover markers only at line start", () => {
    expect(hasConflictMarkers("a\n<<<<<<< ours\nb")).toBe(true);
    expect(hasConflictMarkers("x <<<<<<< y")).toBe(false);
    expect(hasConflictMarkers("clean")).toBe(false);
  });
});

describe("validateRebase", () => {
  const s = (action: RebaseStep["action"], message: string | null = null): RebaseStep => ({ oid: "x", action, message });

  it("rejects squash or fixup as the first kept commit", () => {
    expect(validateRebase([s("squash"), s("pick")])).toBe("first-squash");
    expect(validateRebase([s("drop"), s("fixup")])).toBe("first-squash");
    expect(validateRebase([s("pick"), s("squash")])).toBeNull();
  });

  it("requires a message for rewords", () => {
    expect(validateRebase([s("reword", "  ")])).toBe("needs-message");
    expect(validateRebase([s("reword", "new")])).toBeNull();
  });
});

describe("moveItem", () => {
  it("moves without mutating", () => {
    const a = [1, 2, 3];
    expect(moveItem(a, 0, 2)).toEqual([2, 3, 1]);
    expect(a).toEqual([1, 2, 3]);
    expect(moveItem(a, 5, 0)).toBe(a);
  });
});
