import { describe, it, expect } from "vitest";
import type { CommitNode } from "$lib/types";
import { pickOrder, rangeSelect, revertOrder, selectedNodes, squashPlan, toggleSelected } from "$lib/utils/selection";

function node(oid: string, parents: string[], row: number): CommitNode {
  return {
    oid, short_oid: oid.slice(0, 7), message: oid, body: "", author_name: "", author_email: "",
    author_timestamp: 0, parents, refs: [], column: 0, row, color_index: 0, dimmed: false, signed: false,
  };
}

// d → c → b → a (newest first), plus a merge m with parents d and x.
const a = node("a".repeat(40), [], 4);
const b = node("b".repeat(40), [a.oid], 3);
const c = node("c".repeat(40), [b.oid], 2);
const d = node("d".repeat(40), [c.oid], 1);
const m = node("e".repeat(40), [d.oid, "f".repeat(40)], 0);
const nodes = [m, d, c, b, a];

describe("multi-selection", () => {
  it("toggles", () => {
    expect(toggleSelected([], "x")).toEqual(["x"]);
    expect(toggleSelected(["x", "y"], "x")).toEqual(["y"]);
  });

  it("selects ranges in either direction", () => {
    expect(rangeSelect(nodes, d.oid, b.oid)).toEqual([d.oid, c.oid, b.oid]);
    expect(rangeSelect(nodes, b.oid, d.oid)).toEqual([d.oid, c.oid, b.oid]);
    expect(rangeSelect(nodes, "missing", b.oid)).toEqual([b.oid]);
  });

  it("orders cherry-picks oldest first and reverts newest first", () => {
    const sel = selectedNodes(nodes, [b.oid, d.oid]);
    expect(sel.map((n) => n.oid)).toEqual([d.oid, b.oid]);
    expect(pickOrder(sel)).toEqual([b.oid, d.oid]);
    expect(revertOrder(sel)).toEqual([d.oid, b.oid]);
  });

  it("squashes a contiguous run into its oldest commit", () => {
    const plan = squashPlan(selectedNodes(nodes, [d.oid, c.oid, b.oid]));
    expect(plan?.base).toBe(a.oid);
    expect(plan?.preset).toEqual({ [d.oid]: "squash", [c.oid]: "squash", [b.oid]: "pick" });
  });

  it("refuses gaps, merges, root commits and single commits", () => {
    expect(squashPlan(selectedNodes(nodes, [d.oid, b.oid]))).toBeNull();
    expect(squashPlan(selectedNodes(nodes, [m.oid, d.oid]))).toBeNull();
    expect(squashPlan(selectedNodes(nodes, [b.oid, a.oid]))).toBeNull();
    expect(squashPlan(selectedNodes(nodes, [c.oid]))).toBeNull();
  });
});
