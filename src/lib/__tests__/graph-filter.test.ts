import { describe, it, expect, beforeEach } from "vitest";
import { EMPTY_FILTER, fullRefName, isFiltered, loadFilter, pruneFilter, saveFilter, toggleHidden, toggleSolo } from "$lib/utils/graph-filter";

describe("graph filter", () => {
  beforeEach(() => localStorage.clear());

  it("builds full ref names", () => {
    expect(fullRefName({ name: "main", kind: "localbranch" })).toBe("refs/heads/main");
    expect(fullRefName({ name: "origin/main", kind: "remotebranch" })).toBe("refs/remotes/origin/main");
    expect(fullRefName({ name: "v1", kind: "tag" })).toBe("refs/tags/v1");
  });

  it("hiding and soloing exclude each other", () => {
    const hidden = toggleHidden(EMPTY_FILTER, "refs/heads/a");
    expect(hidden.hidden).toEqual(["refs/heads/a"]);
    const solo = toggleSolo(hidden, "refs/heads/a");
    expect(solo).toMatchObject({ hidden: [], solo: ["refs/heads/a"] });
    expect(toggleSolo(solo, "refs/heads/a").solo).toEqual([]);
    expect(toggleHidden(solo, "refs/heads/a")).toMatchObject({ hidden: ["refs/heads/a"], solo: [] });
  });

  it("knows when it filters anything", () => {
    expect(isFiltered(EMPTY_FILTER)).toBe(false);
    expect(isFiltered({ ...EMPTY_FILTER, author: "  " })).toBe(false);
    expect(isFiltered({ ...EMPTY_FILTER, mine: true })).toBe(true);
    expect(isFiltered({ ...EMPTY_FILTER, since: 0 })).toBe(true);
  });

  it("drops refs that no longer exist, keeping identity when nothing changes", () => {
    const f = { ...EMPTY_FILTER, hidden: ["refs/heads/a", "refs/heads/gone"] };
    expect(pruneFilter(f, new Set(["refs/heads/a"])).hidden).toEqual(["refs/heads/a"]);
    const same = { ...EMPTY_FILTER, hidden: ["refs/heads/a"] };
    expect(pruneFilter(same, new Set(["refs/heads/a"]))).toBe(same);
  });

  it("is saved per repository and survives bad data", () => {
    saveFilter("/r", { ...EMPTY_FILTER, solo: ["refs/heads/x"], since: 5 });
    expect(loadFilter("/r")).toEqual({ ...EMPTY_FILTER, solo: ["refs/heads/x"], since: 5 });
    expect(loadFilter("/other")).toEqual(EMPTY_FILTER);
    saveFilter("/r", EMPTY_FILTER);
    expect(localStorage.getItem("gitferrum-graph-filter:/r")).toBeNull();
    localStorage.setItem("gitferrum-graph-filter:/bad", "{nope");
    expect(loadFilter("/bad")).toEqual(EMPTY_FILTER);
    localStorage.setItem("gitferrum-graph-filter:/odd", JSON.stringify({ hidden: [1, "refs/heads/y"], since: "x" }));
    expect(loadFilter("/odd")).toMatchObject({ hidden: ["refs/heads/y"], since: null });
  });
});
