import { describe, it, expect } from "vitest";
import type { DiffLine, FileDiff } from "$lib/types";
import { wordDiff, hunkWordDiff, markRanges, markHits, findHits, imageType, imageSides } from "$lib/utils/diff-view";

const line = (kind: DiffLine["kind"], content: string): DiffLine => ({
  kind,
  content,
  old_line_no: kind === "add" ? null : 1,
  new_line_no: kind === "remove" ? null : 1,
  no_eol: false,
});

const text = (s: string, ranges: [number, number][]) => ranges.map(([a, b]) => s.slice(a, b));

describe("wordDiff", () => {
  it("finds the changed word on each side", () => {
    const a = "let total = price * 2;";
    const b = "let total = cost * 2;";
    const d = wordDiff(a, b)!;
    expect(text(a, d.old)).toEqual(["price"]);
    expect(text(b, d.new)).toEqual(["cost"]);
  });

  it("joins neighbouring changed words across the space between them", () => {
    const a = "call(alpha beta, x)";
    const b = "call(gamma delta, x)";
    const d = wordDiff(a, b)!;
    expect(text(a, d.old)).toEqual(["alpha beta"]);
    expect(text(b, d.new)).toEqual(["gamma delta"]);
  });

  it("marks only the addition when words were inserted", () => {
    const a = "return value;";
    const b = "return await value;";
    const d = wordDiff(a, b)!;
    expect(d.old).toEqual([]);
    expect(text(b, d.new)).toEqual(["await "]);
  });

  it("handles accented words as words", () => {
    const d = wordDiff("canción vieja", "canción nueva")!;
    expect(text("canción nueva", d.new)).toEqual(["nueva"]);
  });

  it("gives up on lines with little in common", () => {
    expect(wordDiff("import x from 'y';", "const total = compute(a, b);")).toBeNull();
  });

  it("is null for identical or empty lines", () => {
    expect(wordDiff("same", "same")).toBeNull();
    expect(wordDiff("", "something")).toBeNull();
  });
});

describe("hunkWordDiff", () => {
  it("pairs removals with additions in each change block", () => {
    const lines = [line("context", "a"), line("remove", "x = 1"), line("add", "x = 2"), line("context", "b")];
    const marks = hunkWordDiff(lines);
    expect(marks.get(1)).toEqual([[4, 5]]);
    expect(marks.get(2)).toEqual([[4, 5]]);
    expect(marks.has(0)).toBe(false);
  });

  it("leaves unpaired lines alone", () => {
    const marks = hunkWordDiff([line("add", "new line"), line("context", "c")]);
    expect(marks.size).toBe(0);
  });
});

describe("markRanges", () => {
  it("splits segments at range edges", () => {
    const segs = [{ content: "let ", color: "a" }, { content: "price", color: "b" }, { content: " = 1", color: "c" }];
    const out = markRanges(segs, [[6, 11]]);
    expect(out.map((s) => [s.content, s.color, s.mark])).toEqual([
      ["let ", "a", false],
      ["pr", "b", false],
      ["ice", "b", true],
      [" =", "c", true],
      [" 1", "c", false],
    ]);
  });

  it("keeps the text intact", () => {
    const out = markRanges([{ content: "abcdef" }], [[0, 2], [4, 6]]);
    expect(out.map((s) => s.content).join("")).toBe("abcdef");
    expect(out.filter((s) => s.mark).map((s) => s.content)).toEqual(["ab", "ef"]);
  });
});

describe("images", () => {
  const file = (status: FileDiff["status"], path = "img/logo.png", old_path: string | null = null): FileDiff => ({
    path,
    old_path,
    status,
    hunks: [],
    is_binary: true,
  });

  it("knows image types by extension", () => {
    expect(imageType("a/B.PNG")).toBe("image/png");
    expect(imageType("x.jpeg")).toBe("image/jpeg");
    expect(imageType("x.svg")).toBe("image/svg+xml");
    expect(imageType("x.psd")).toBeNull();
  });

  it("compares a commit with its first parent", () => {
    expect(imageSides(file("modified"), { kind: "commit", commit: "abc" })).toEqual({
      before: { rev: "abc^1", path: "img/logo.png" },
      after: { rev: "abc", path: "img/logo.png" },
    });
  });

  it("compares one commit with another", () => {
    expect(imageSides(file("renamed", "new.png", "old.png"), { kind: "compare", from: "aaa", to: "bbb" })).toEqual({
      before: { rev: "aaa", path: "old.png" },
      after: { rev: "bbb", path: "new.png" },
    });
  });

  it("uses the old path of a rename", () => {
    expect(imageSides(file("renamed", "new.png", "old.png"), { kind: "staged" }).before).toEqual({ rev: "HEAD", path: "old.png" });
  });

  it("has no before for an added file and no after for a deleted one", () => {
    expect(imageSides(file("added"), { kind: "unstaged" }).before).toBeNull();
    expect(imageSides(file("deleted"), { kind: "unstaged" }).after).toBeNull();
    expect(imageSides(file("modified"), { kind: "unstaged" })).toEqual({
      before: { rev: "", path: "img/logo.png" },
      after: { rev: null, path: "img/logo.png" },
    });
  });
});

describe("findHits / markHits", () => {
  it("finds every occurrence, ignoring case", () => {
    expect(findHits("Parse(parse) PARSE", "parse")).toEqual([[0, 5], [6, 11], [13, 18]]);
    expect(findHits("aaaa", "aa")).toEqual([[0, 2], [2, 4]]);
    expect(findHits("abc", "")).toEqual([]);
    expect(findHits("abc", "x")).toEqual([]);
  });

  it("flags hits on top of word marks and colors", () => {
    const segs = markRanges([{ content: "let ", color: "a" }, { content: "value", color: "b" }], [[0, 3]]);
    const out = markHits(segs, findHits("let value", "t va"));
    expect(out.map((s) => [s.content, s.color, s.mark, s.hit])).toEqual([
      ["le", "a", true, false],
      ["t", "a", true, true],
      [" ", "a", false, true],
      ["va", "b", false, true],
      ["lue", "b", false, false],
    ]);
  });
});
