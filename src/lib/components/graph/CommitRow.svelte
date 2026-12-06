<script lang="ts">
  import Avatar from "../Avatar.svelte";
  import type { CommitNode } from "$lib/types";
  import { relativeTime } from "$lib/utils/time";
  import { ROW_HEIGHT } from "$lib/utils/graph-layout";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { startRefDrag, allowRefDrop, dropRef } from "$lib/services/branch-drop";
  import type { RefLabel } from "$lib/types";
  import type { CiStatus } from "$lib/types";
  import { Lock } from "lucide-svelte";
  import CiBadge from "../CiBadge.svelte";

  /** Label a drag is hovering. */
  let dropOver = $state<string | null>(null);
  const draggable = (ref: RefLabel) => ref.kind !== "tag";

  let {
    commit,
    selected = false,
    multiSelected = false,
    matched = false,
    bisect = null,
    ci = null,
    graphWidth,
    onclick,
    oncontextmenu,
  }: {
    commit: CommitNode;
    selected?: boolean;
    /** Part of a Cmd/Shift-click selection. */
    multiSelected?: boolean;
    /** Matches the current search. */
    matched?: boolean;
    /** How bisect has marked this commit. */
    bisect?: "good" | "bad" | "skip" | null;
    /** Build status of this commit, when the forge reported one. */
    ci?: CiStatus | null;
    graphWidth: number;
    onclick: (e: MouseEvent) => void;
    oncontextmenu?: (e: MouseEvent) => void;
  } = $props();
</script>

<button
  data-commit-row={commit.oid}
  {onclick}
  {oncontextmenu}
  class="@container absolute left-0 flex w-full items-center border-b border-border text-left transition-colors hover:bg-bg-hover"
  class:bg-bg-tertiary={selected}
  class:multi-selected={multiSelected}
  class:opacity-35={commit.dimmed && !selected && !multiSelected}
  data-selected={selected || multiSelected ? "" : undefined}
  class:search-match={matched}
  style="top: {commit.row * ROW_HEIGHT}px; height: {ROW_HEIGHT}px; padding-left: {graphWidth}px"
>
  <span class="flex shrink-0 w-[72px] items-center gap-0.5 font-mono text-xs text-accent">
    {commit.short_oid}
    {#if commit.signed}
      <span data-signed title={i18n.t.signed} class="text-text-muted"><Lock size={9} /></span>
    {/if}
    <CiBadge status={ci} size={10} />
  </span>

  <span class="min-w-0 flex-1 truncate px-2 text-sm text-text-primary">
    {commit.message}

    {#if bisect}
      <span
        data-bisect-mark={bisect}
        class="ml-1 inline-block rounded px-1 text-[10px] font-semibold leading-4 {bisect === 'good'
          ? 'bg-diff-add/20 text-diff-add'
          : bisect === 'bad'
            ? 'bg-diff-remove/20 text-diff-remove'
            : 'bg-bg-hover text-text-muted'}"
      >
        {bisect === "good" ? i18n.t.bisectChipGood : bisect === "bad" ? i18n.t.bisectChipBad : i18n.t.bisectChipSkip}
      </span>
    {/if}

    {#each commit.refs as ref}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <span
        data-ref={ref.name}
        draggable={draggable(ref)}
        ondragstart={(e) => { e.stopPropagation(); startRefDrag(e, { name: ref.name, kind: ref.kind }); }}
        ondragover={(e) => { if (draggable(ref) && allowRefDrop(e)) dropOver = ref.name; }}
        ondragleave={() => dropOver === ref.name && (dropOver = null)}
        ondrop={(e) => { dropOver = null; if (draggable(ref)) dropRef(e, { name: ref.name, kind: ref.kind }); }}
        class="ml-1 inline-block rounded px-1 py-0 text-[10px] font-medium leading-4 {ref.kind === 'localbranch' ? 'ref-local' : ref.kind === 'remotebranch' ? 'ref-remote' : 'ref-tag'}"
        class:cursor-grab={draggable(ref)}
        class:ref-drop-target={dropOver === ref.name}
      >
        {ref.name}
      </span>
    {/each}
  </span>

  <!-- Narrow pane: drop author, then date, so the message stays readable. -->
  <span class="hidden w-[140px] shrink-0 items-center gap-1.5 px-2 text-xs text-text-secondary @[30rem]:flex">
    <Avatar name={commit.author_name} email={commit.author_email} size={16} />
    <span class="min-w-0 truncate">{commit.author_name}</span>
  </span>
  <span class="hidden w-[80px] shrink-0 pr-3 text-right text-xs text-text-muted @[20rem]:block">{relativeTime(commit.author_timestamp, i18n.t)}</span>
</button>

<style>
  .multi-selected {
    background-color: color-mix(in srgb, var(--color-accent) 14%, transparent);
    box-shadow: inset 3px 0 0 var(--color-accent);
  }
  .search-match {
    box-shadow: inset -3px 0 0 var(--search-match);
    background-color: color-mix(in srgb, var(--search-match) 8%, transparent);
  }
  :global(.ref-local) {
    background-color: color-mix(in srgb, var(--ref-local) 20%, transparent);
    color: var(--ref-local);
  }
  :global(.ref-remote) {
    background-color: color-mix(in srgb, var(--ref-remote) 20%, transparent);
    color: var(--ref-remote);
  }
  :global(.ref-tag) {
    background-color: color-mix(in srgb, var(--ref-tag) 20%, transparent);
    color: var(--ref-tag);
  }
</style>
