<script lang="ts">
  import { themeStore } from "$lib/stores/theme.svelte";
  import type { CommitNode, GraphEdge } from "$lib/types";
  import {
    laneColor,
    laneX,
    rowY,
    edgePath,
    edgeIntersects,
    ROW_HEIGHT,
    NODE_RADIUS,
  } from "$lib/utils/graph-layout";

  let {
    nodes,
    edges,
    first,
    last,
    width,
    headOid = null,
  }: {
    /** All loaded nodes; only rows first..last are drawn. */
    nodes: CommitNode[];
    edges: GraphEdge[];
    first: number;
    last: number;
    width: number;
    headOid?: string | null;
  } = $props();

  // The SVG only spans the rendered window, so it stays small no matter how
  // long the history is. Content is shifted up by the window's offset.
  let top = $derived(first * ROW_HEIGHT);
  let height = $derived(Math.max(0, last - first + 1) * ROW_HEIGHT);

  let visibleNodes = $derived(nodes.slice(first, last + 1));
  let visibleEdges = $derived(edges.filter((e) => edgeIntersects(e, first, last)));
  let light = $derived(themeStore.resolved === "light");
</script>

<svg
  class="pointer-events-none absolute left-0 overflow-hidden"
  style="top: {top}px"
  {width}
  {height}
>
  <g transform="translate(0, {-top})">
    {#each visibleEdges as edge (edge.from_oid + edge.to_oid)}
      <path
        d={edgePath(edge)}
        fill="none"
        stroke={laneColor(edge.color_index, light)}
        stroke-width="2"
        stroke-linecap="round"
        opacity="0.75"
      />
    {/each}

    {#each visibleNodes as node (node.oid)}
      {@const cx = laneX(node.column)}
      {@const cy = rowY(node.row)}
      {#if node.oid === headOid}
        <circle {cx} {cy} r={NODE_RADIUS + 3} fill="none" stroke={laneColor(node.color_index, light)} stroke-width="1.5" />
      {/if}
      <circle
        {cx}
        {cy}
        r={node.parents.length > 1 ? NODE_RADIUS - 1 : NODE_RADIUS}
        fill={laneColor(node.color_index, light)}
        stroke="var(--color-bg-primary)"
        stroke-width="1.5"
      />
    {/each}
  </g>
</svg>
