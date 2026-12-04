import { describe, it, expect } from "vitest";
import { fuzzyFilter, fuzzyMatch } from "$lib/utils/fuzzy";

describe("fuzzy matching", () => {
  it("matches characters in order, case-insensitively", () => {
    expect(fuzzyMatch("nb", "New branch")?.indices).toEqual([0, 4]);
    expect(fuzzyMatch("hn", "New branch")).toBeNull();
    expect(fuzzyMatch("PUSH", "push")).not.toBeNull();
  });

  it("matches everything with an empty query", () => {
    expect(fuzzyMatch("  ", "anything")).toEqual({ score: 0, indices: [] });
  });

  it("ranks substrings and word starts first", () => {
    const items = ["Unblock", "New branch", "Checkout feature/new-button"];
    expect(fuzzyFilter(items, "nb", (s) => s).map((r) => r.item)).toEqual([
      "New branch",
      "Checkout feature/new-button",
      "Unblock",
    ]);
    expect(fuzzyFilter(["Pull", "Push", "Fetch"], "pu", (s) => s).map((r) => r.item)).toEqual(["Pull", "Push"]);
  });

  it("keeps the original order without a query", () => {
    expect(fuzzyFilter(["b", "a"], "", (s) => s).map((r) => r.item)).toEqual(["b", "a"]);
  });
});
