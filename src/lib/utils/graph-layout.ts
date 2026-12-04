import type { GraphEdge } from "$lib/types";

export const LANE_COLORS = [
  "#f97316", // orange (accent)
  "#38bdf8", // sky blue
  "#a78bfa", // violet
  "#4ade80", // green
  "#fb7185", // rose
  "#facc15", // yellow
  "#2dd4bf", // teal
  "#f472b6", // pink
];

/** Same hues, deep enough to read on a white background. */
export const LANE_COLORS_LIGHT = [
  "#ea580c",
  "#0284c7",
  "#7c3aed",
  "#16a34a",
  "#e11d48",
  "#ca8a04",
  "#0d9488",
  "#db2777",
];

export const ROW_HEIGHT = 32;
export const LANE_WIDTH = 20;
export const NODE_RADIUS = 4;
export const GRAPH_PADDING = 16;
/** The graph column never grows past this; extra lanes are clipped. */
export const MAX_GRAPH_WIDTH = 320;
/** Rows rendered above and below the viewport. */
export const OVERSCAN_ROWS = 15;

export function laneColor(index: number, light = false): string {
  const colors = light ? LANE_COLORS_LIGHT : LANE_COLORS;
  return colors[index % colors.length];
}

export function laneX(column: number): number {
  return GRAPH_PADDING + column * LANE_WIDTH + LANE_WIDTH / 2;
}

export function rowY(row: number): number {
  return row * ROW_HEIGHT + ROW_HEIGHT / 2;
}

/** Width of the graph column for a history whose widest lane is `maxColumn`. */
export function graphWidth(maxColumn: number): number {
  return Math.min(MAX_GRAPH_WIDTH, (maxColumn + 1) * LANE_WIDTH + GRAPH_PADDING * 2);
}

/** First and last row (inclusive) to render for the current scroll position. */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowCount: number,
  overscan = OVERSCAN_ROWS,
): { first: number; last: number } {
  if (rowCount === 0) return { first: 0, last: -1 };
  const first = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - overscan);
  const last = Math.min(
    rowCount - 1,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + overscan,
  );
  return { first, last };
}

/** Whether any part of the edge is between rows `first` and `last`. */
export function edgeIntersects(edge: GraphEdge, first: number, last: number): boolean {
  return edge.from_row <= last && edge.to_row >= first;
}

/**
 * SVG path for an edge, routed like GitKraken: the line leaves the child,
 * bends into its travel lane within one row, runs straight down that lane,
 * and bends into the parent's column in the last row before it.
 */
export function edgePath(edge: GraphEdge): string {
  const x1 = laneX(edge.from_column);
  const xl = laneX(edge.lane);
  const x2 = laneX(edge.to_column);
  const y1 = rowY(edge.from_row);
  const y2 = rowY(edge.to_row);
  const half = ROW_HEIGHT / 2;

  if (x1 === xl && xl === x2) {
    return `M ${x1} ${y1} L ${x2} ${y2}`;
  }

  // Adjacent rows: a single bend, whatever the lane.
  if (edge.to_row - edge.from_row <= 1) {
    return `M ${x1} ${y1} C ${x1} ${y1 + half}, ${x2} ${y2 - half}, ${x2} ${y2}`;
  }

  let d = `M ${x1} ${y1}`;
  let y = y1;

  if (xl !== x1) {
    y = y1 + ROW_HEIGHT;
    d += ` C ${x1} ${y1 + half}, ${xl} ${y - half}, ${xl} ${y}`;
  }

  const laneEnd = xl !== x2 ? y2 - ROW_HEIGHT : y2;
  if (laneEnd > y) {
    d += ` L ${xl} ${laneEnd}`;
    y = laneEnd;
  }

  if (xl !== x2) {
    d += ` C ${xl} ${y + half}, ${x2} ${y2 - half}, ${x2} ${y2}`;
  }

  return d;
}
