import { describe, it, expect } from "vitest";
import {
  LANE_COLORS,
  ROW_HEIGHT,
  LANE_WIDTH,
  NODE_RADIUS,
  GRAPH_PADDING,
  laneColor,
  laneX,
  rowY,
  graphWidth,
  visibleRange,
  edgeIntersects,
  edgePath,
  MAX_GRAPH_WIDTH,
} from "$lib/utils/graph-layout";
import type { GraphEdge } from "$lib/types";

function edge(partial: Partial<GraphEdge>): GraphEdge {
  return {
    from_oid: "a",
    to_oid: "b",
    color_index: 0,
    from_row: 0,
    from_column: 0,
    to_row: 1,
    to_column: 0,
    lane: 0,
    ...partial,
  };
}

describe("graph-layout", () => {
  describe("constants", () => {
    it("has 8 lane colors", () => {
      expect(LANE_COLORS).toHaveLength(8);
    });

    it("has valid hex colors", () => {
      for (const color of LANE_COLORS) {
        expect(color).toMatch(/^#[0-9a-f]{6}$/);
      }
    });

    it("has reasonable dimensions", () => {
      expect(ROW_HEIGHT).toBeGreaterThan(0);
      expect(LANE_WIDTH).toBeGreaterThan(0);
      expect(NODE_RADIUS).toBeGreaterThan(0);
      expect(GRAPH_PADDING).toBeGreaterThan(0);
    });
  });

  describe("laneColor", () => {
    it("returns the correct color for index 0", () => {
      expect(laneColor(0)).toBe("#f97316");
    });

    it("wraps around for indices beyond the array length", () => {
      expect(laneColor(8)).toBe(laneColor(0));
      expect(laneColor(9)).toBe(laneColor(1));
    });
  });

  describe("laneX", () => {
    it("returns padding + half lane width for column 0", () => {
      expect(laneX(0)).toBe(GRAPH_PADDING + LANE_WIDTH / 2);
    });

    it("increases by LANE_WIDTH for each column", () => {
      const x0 = laneX(0);
      const x1 = laneX(1);
      const x2 = laneX(2);
      expect(x1 - x0).toBe(LANE_WIDTH);
      expect(x2 - x1).toBe(LANE_WIDTH);
    });
  });

  describe("graphWidth", () => {
    it("fits all lanes of a narrow history", () => {
      expect(graphWidth(0)).toBe(LANE_WIDTH + GRAPH_PADDING * 2);
      expect(graphWidth(2)).toBe(3 * LANE_WIDTH + GRAPH_PADDING * 2);
    });

    it("is capped for very wide histories", () => {
      expect(graphWidth(500)).toBe(MAX_GRAPH_WIDTH);
    });
  });

  describe("visibleRange", () => {
    it("is empty when there are no rows", () => {
      expect(visibleRange(0, 500, 0)).toEqual({ first: 0, last: -1 });
    });

    it("covers the viewport plus overscan, clamped to the rows", () => {
      const r = visibleRange(ROW_HEIGHT * 100, ROW_HEIGHT * 10, 1000, 5);
      expect(r).toEqual({ first: 95, last: 115 });
      expect(visibleRange(0, ROW_HEIGHT * 10, 8, 5)).toEqual({ first: 0, last: 7 });
    });
  });

  describe("edgeIntersects", () => {
    it("keeps long edges that pass through the window", () => {
      expect(edgeIntersects(edge({ from_row: 0, to_row: 5000 }), 100, 140)).toBe(true);
    });

    it("drops edges entirely above or below", () => {
      expect(edgeIntersects(edge({ from_row: 0, to_row: 50 }), 100, 140)).toBe(false);
      expect(edgeIntersects(edge({ from_row: 141, to_row: 150 }), 100, 140)).toBe(false);
    });
  });

  describe("edgePath", () => {
    it("is a straight line within one lane", () => {
      const d = edgePath(edge({ from_row: 0, to_row: 4 }));
      expect(d).toBe(`M ${laneX(0)} ${rowY(0)} L ${laneX(0)} ${rowY(4)}`);
    });

    it("bends once between adjacent rows", () => {
      const d = edgePath(edge({ from_row: 2, to_row: 3, to_column: 1, lane: 1 }));
      expect(d.match(/C/g)).toHaveLength(1);
      expect(d.endsWith(`${laneX(1)} ${rowY(3)}`)).toBe(true);
    });

    it("leaves the child into a merge lane and runs straight down", () => {
      // merge parent: from column 0, travels in lane 1, parent sits in lane 1
      const d = edgePath(edge({ from_row: 0, to_row: 6, to_column: 1, lane: 1 }));
      expect(d).toContain(`L ${laneX(1)} ${rowY(6)}`);
      expect(d.match(/C/g)).toHaveLength(1);
    });

    it("runs down its own lane and converges into the parent", () => {
      // branch in column 2 whose parent was placed in column 0
      const d = edgePath(edge({ from_row: 0, from_column: 2, lane: 2, to_row: 6, to_column: 0 }));
      expect(d.startsWith(`M ${laneX(2)} ${rowY(0)} L ${laneX(2)} ${rowY(5)}`)).toBe(true);
      expect(d.endsWith(`${laneX(0)} ${rowY(6)}`)).toBe(true);
    });
  });
});
