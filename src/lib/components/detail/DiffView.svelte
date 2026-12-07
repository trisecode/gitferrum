<script lang="ts">
  import type { DiffContext, DiffLine, FileDiff, HunkAction } from "$lib/types";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { applyHunk } from "$lib/services/repo-actions";
  import {
    toSplitRows,
    changedLinesBetween,
    supportsPartialStaging,
    displayContent,
    countLines,
    hunkWordDiff,
    markRanges,
    markHits,
    findHits,
    imageType,
    type DiffSource,
    type Range,
  } from "$lib/utils/diff-view";
  import { reloadDiff, openEditor } from "$lib/services/repo-actions";
  import { canOpenDiffTool, openInDiffTool } from "$lib/services/tools";
  import ImageDiff from "./ImageDiff.svelte";
  import { themeStore } from "$lib/stores/theme.svelte";
  import { highlightFile, type HighlightedFile, type Token } from "$lib/utils/highlight";
  import ConfirmDialog from "../ConfirmDialog.svelte";
  import { Plus, Minus, Trash2, X, SquareArrowOutUpRight, FileCode } from "lucide-svelte";

  let {
    files,
    context = null,
    source = null,
    onoptions,
  }: {
    files: FileDiff[];
    context?: DiffContext | null;
    /** Where the files come from: needed for images and external tools. */
    source?: DiffSource | null;
    /** Diff options changed; the owner reloads (default: the detail pane's diff). */
    onoptions?: () => void;
  } = $props();

  /** Lines rendered before the user asks for the rest. */
  const LINE_BUDGET = 2000;

  let highlights = $state<(HighlightedFile | null)[]>([]);
  let selection = $state<{ file: number; hunk: number; lines: number[] } | null>(null);
  let anchor: number | null = null;
  let showAll = $state(false);
  let busy = $state(false);
  let confirmDiscard = $state<{ header: string; lines: number[] | null } | null>(null);

  let totalLines = $derived(countLines(files));
  let truncated = $derived(!showAll && totalLines > LINE_BUDGET);

  // New diff → reset selection and recompute colors.
  $effect(() => {
    const current = files;
    const theme = themeStore.resolved;
    selection = null;
    anchor = null;
    showAll = false;
    highlights = [];
    current.forEach((file, i) => {
      highlightFile(file, theme).then((h) => {
        if (files === current) highlights[i] = h;
      });
    });
  });

  /**
   * Hunks to render per file, honoring the line budget. One huge hunk is
   * cut too (`lines` shown of it): DOM size, not the diff, is what is slow.
   */
  let visibleHunks = $derived.by(() => {
    let budget = truncated ? LINE_BUDGET : Infinity;
    return files.map((file) => {
      const out: { idx: number; lines: number }[] = [];
      file.hunks.forEach((h, idx) => {
        if (budget <= 0) return;
        const lines = Math.min(h.lines.length, budget);
        out.push({ idx, lines });
        budget -= lines;
      });
      return out;
    });
  });

  /** The lines of a hunk that are rendered. */
  function shownLines(lines: DiffLine[], count: number): DiffLine[] {
    return count >= lines.length ? lines : lines.slice(0, count);
  }

  /** Changed words per line, per visible hunk ("file:hunk" → line → ranges). */
  let wordMarks = $derived.by(() => {
    const out = new Map<string, Map<number, Range[]>>();
    if (!uiStore.wordDiff) return out;
    files.forEach((file, f) => {
      for (const h of visibleHunks[f] ?? [])
        out.set(`${f}:${h.idx}`, hunkWordDiff(shownLines(file.hunks[h.idx].lines, h.lines)));
    });
    return out;
  });

  function setOption(apply: () => void, reload: boolean) {
    apply();
    if (reload) (onoptions ?? (() => reloadDiff()))();
  }

  function actionsFor(file: FileDiff): HunkAction[] {
    // A whitespace-blind diff does not match the file byte for byte.
    if (!context || !supportsPartialStaging(file) || uiStore.ignoreWhitespace) return [];
    if (context.kind === "unstaged") return ["stage", "discard"];
    if (context.kind === "staged") return ["unstage"];
    return [];
  }

  function toggleLine(fileIdx: number, hunkIdx: number, lineIdx: number, lines: DiffLine[], shift: boolean) {
    if (lines[lineIdx].kind === "context") return;
    const same = selection && selection.file === fileIdx && selection.hunk === hunkIdx;
    let picked = same ? [...selection!.lines] : [];

    if (shift && same && anchor !== null) {
      for (const i of changedLinesBetween(lines, anchor, lineIdx)) {
        if (!picked.includes(i)) picked.push(i);
      }
    } else if (picked.includes(lineIdx)) {
      picked = picked.filter((i) => i !== lineIdx);
    } else {
      picked.push(lineIdx);
    }
    anchor = lineIdx;
    selection = picked.length ? { file: fileIdx, hunk: hunkIdx, lines: picked.sort((a, b) => a - b) } : null;
  }

  function isSelected(fileIdx: number, hunkIdx: number, lineIdx: number): boolean {
    return !!selection && selection.file === fileIdx && selection.hunk === hunkIdx && selection.lines.includes(lineIdx);
  }

  function selectedIn(fileIdx: number, hunkIdx: number): number[] | null {
    return selection && selection.file === fileIdx && selection.hunk === hunkIdx ? selection.lines : null;
  }

  async function run(action: HunkAction, header: string, lines: number[] | null) {
    if (action === "discard") {
      confirmDiscard = { header, lines };
      return;
    }
    await execute(action, header, lines);
  }

  async function execute(action: HunkAction, header: string, lines: number[] | null) {
    if (busy) return;
    busy = true;
    try {
      await applyHunk(action, header, lines);
    } finally {
      busy = false;
    }
  }

  function label(action: HunkAction, n: number | null): string {
    if (n !== null) {
      return action === "stage" ? i18n.t.stageLines(n) : action === "unstage" ? i18n.t.unstageLines(n) : i18n.t.discardLines(n);
    }
    return action === "stage" ? i18n.t.stageHunk : action === "unstage" ? i18n.t.unstageHunk : i18n.t.discardHunk;
  }

  const actionIcon = { stage: Plus, unstage: Minus, discard: Trash2 };

  function tokensFor(fileIdx: number, hunkIdx: number, lineIdx: number): Token[] | null {
    return highlights[fileIdx]?.[hunkIdx]?.[lineIdx] ?? null;
  }
</script>

{#snippet code(fileIdx: number, hunkIdx: number, lineIdx: number, line: DiffLine)}
  {@const tokens = tokensFor(fileIdx, hunkIdx, lineIdx)}
  {@const marks = line.kind === "context" ? undefined : wordMarks.get(`${fileIdx}:${hunkIdx}`)?.get(lineIdx)}
  {@const segments = tokens ?? [{ content: displayContent(line.content), color: undefined }]}
  {@const hits = line.kind === "context" ? [] : findHits(displayContent(line.content), uiStore.codeSearch ?? "")}
  <span class="flex-1 whitespace-pre-wrap break-all text-text-primary">{#if marks || hits.length}{#each markHits(marks ? markRanges(segments, marks) : segments.map((s) => ({ ...s, mark: false })), hits) as t}<span style:color={t.color} class:search-hit={t.hit} class={t.mark ? (line.kind === "add" ? "word-add" : "word-remove") : undefined}>{t.content}</span>{/each}{:else if tokens}{#each tokens as t}<span style:color={t.color}>{t.content}</span>{/each}{:else}{displayContent(line.content)}{/if}{#if line.no_eol}<span class="ml-1 select-none text-text-muted" title="No newline at end of file">⏎̸</span>{/if}</span>
{/snippet}

{#snippet gutter(fileIdx: number, hunkIdx: number, lineIdx: number, lines: DiffLine[], selectable: boolean, numbers: (number | null)[])}
  {@const line = lines[lineIdx]}
  {#if selectable && line.kind !== "context"}
    <button
      class="flex shrink-0 select-none text-text-muted hover:bg-accent/30 hover:text-text-primary"
      onclick={(e) => toggleLine(fileIdx, hunkIdx, lineIdx, lines, e.shiftKey)}
      title={i18n.t.selectLinesHint}
    >
      {#each numbers as n}<span class="w-[40px] pr-2 text-right">{n ?? ""}</span>{/each}
    </button>
  {:else}
    <span class="flex shrink-0 select-none text-text-muted">
      {#each numbers as n}<span class="w-[40px] pr-2 text-right">{n ?? ""}</span>{/each}
    </span>
  {/if}
{/snippet}

<div class="p-3">
  <!-- View mode -->
  <!-- Kept while whitespace is ignored, even with nothing left to show, so it can be turned off. -->
  {#if files.length > 0 || uiStore.ignoreWhitespace}
    <div class="mb-2 flex flex-wrap items-center justify-end gap-x-3 gap-y-1 text-[11px]">
      <label class="flex cursor-pointer items-center gap-1 text-text-secondary hover:text-text-primary" title={i18n.t.ignoreWhitespaceHint}>
        <input
          type="checkbox"
          data-diff-option="ignore-whitespace"
          checked={uiStore.ignoreWhitespace}
          onchange={(e) => setOption(() => uiStore.setIgnoreWhitespace(e.currentTarget.checked), true)}
          class="h-3 w-3 accent-accent"
        />
        {i18n.t.ignoreWhitespace}
      </label>
      <label class="flex cursor-pointer items-center gap-1 text-text-secondary hover:text-text-primary" title={i18n.t.wordDiffHint}>
        <input
          type="checkbox"
          data-diff-option="word-diff"
          checked={uiStore.wordDiff}
          onchange={(e) => setOption(() => uiStore.setWordDiff(e.currentTarget.checked), false)}
          class="h-3 w-3 accent-accent"
        />
        {i18n.t.wordDiff}
      </label>
      <div class="flex overflow-hidden rounded border border-border">
        <button
          class="px-2 py-0.5 transition-colors hover:bg-bg-hover"
          class:bg-bg-tertiary={uiStore.diffMode === "unified"}
          class:text-text-primary={uiStore.diffMode === "unified"}
          class:text-text-muted={uiStore.diffMode !== "unified"}
          onclick={() => uiStore.setDiffMode("unified")}
        >{i18n.t.unifiedView}</button>
        <button
          class="border-l border-border px-2 py-0.5 transition-colors hover:bg-bg-hover"
          class:bg-bg-tertiary={uiStore.diffMode === "split"}
          class:text-text-primary={uiStore.diffMode === "split"}
          class:text-text-muted={uiStore.diffMode !== "split"}
          onclick={() => uiStore.setDiffMode("split")}
        >{i18n.t.splitView}</button>
      </div>
    </div>
  {/if}

  {#if files.length === 0 && uiStore.ignoreWhitespace}
    <div data-whitespace-only class="py-6 text-center text-xs text-text-muted">{i18n.t.whitespaceOnlyAll}</div>
  {:else if context && files.length === 0}
    <div class="py-6 text-center text-xs text-text-muted">{i18n.t.noChangesInFile}</div>
  {/if}

  {#each files as file, fileIdx}
    {@const actions = actionsFor(file)}
    {#if file.is_binary && source && imageType(file.path)}
      <ImageDiff {file} {source} />
    {:else if file.is_binary}
      <div class="mb-4 rounded bg-bg-tertiary px-3 py-2 text-xs text-text-muted">
        {file.path} — {i18n.t.binary}
      </div>
    {:else if file.hunks.length === 0 && uiStore.ignoreWhitespace}
      <div data-whitespace-only class="mb-4 rounded bg-bg-tertiary px-3 py-2 text-xs text-text-muted">
        {file.path} — {i18n.t.whitespaceOnly}
      </div>
    {:else if file.hunks.length > 0}
      <div class="mb-4">
        <div class="mb-1 flex items-center gap-2 rounded-t bg-bg-tertiary px-3 py-1 text-xs font-medium text-text-secondary">
          <span class="min-w-0 flex-1 truncate">{#if file.old_path}<span class="text-text-muted">{file.old_path} → </span>{/if}{file.path}</span>
          {#if context && file.status !== "deleted"}
            <button
              onclick={() => openEditor(file.path)}
              data-diff-edit
              title={i18n.t.editFile}
              aria-label={i18n.t.editFile}
              class="shrink-0 rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            ><FileCode size={11} /></button>
          {/if}
          {#if canOpenDiffTool(source)}
            <button
              onclick={() => openInDiffTool(file, source!)}
              title={i18n.t.openDiffTool}
              aria-label={i18n.t.openDiffTool}
              class="shrink-0 rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            ><SquareArrowOutUpRight size={11} /></button>
          {/if}
        </div>

        {#each visibleHunks[fileIdx] ?? [] as { idx: hunkIdx, lines: shown } (file.hunks[hunkIdx].header)}
          {@const hunk = file.hunks[hunkIdx]}
          {@const lines = shownLines(hunk.lines, shown)}
          {@const picked = selectedIn(fileIdx, hunkIdx)}
          <div data-hunk={hunk.header} class="mb-2 overflow-hidden rounded-b border border-border">
            <div class="flex items-center gap-1 bg-bg-tertiary px-3 py-0.5">
              <span class="min-w-0 flex-1 truncate font-mono text-[10px] text-text-muted">{hunk.header}</span>
              {#if picked}
                <button
                  class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
                  title={i18n.t.clearSelection}
                  onclick={() => (selection = null)}
                ><X size={11} /></button>
              {/if}
              {#each actions as action}
                {@const Icon = actionIcon[action]}
                <button
                  disabled={busy}
                  onclick={() => run(action, hunk.header, picked)}
                  class="flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[10px] transition-colors hover:bg-bg-hover disabled:opacity-40
                    {action === 'discard' ? 'text-text-muted hover:text-diff-remove' : 'text-text-secondary hover:text-text-primary'}"
                >
                  <Icon size={11} />
                  {label(action, picked ? picked.length : null)}
                </button>
              {/each}
            </div>

            <div class="font-mono text-xs leading-5">
              {#if uiStore.diffMode === "split"}
                {#each toSplitRows(lines) as row}
                  <div class="grid grid-cols-2">
                    {#each [row.left, row.right] as cell, side}
                      {#if cell}
                        {@const changed = cell.line.kind !== "context"}
                        <div
                          class="flex min-w-0 pr-1 {side === 0 ? 'border-r border-border' : ''}"
                          class:bg-diff-remove-bg={changed && side === 0}
                          class:bg-diff-add-bg={changed && side === 1}
                          class:selected-line={changed && isSelected(fileIdx, hunkIdx, cell.index)}
                        >
                          {@render gutter(fileIdx, hunkIdx, cell.index, hunk.lines, actions.length > 0, [side === 0 ? cell.line.old_line_no : cell.line.new_line_no])}
                          {@render code(fileIdx, hunkIdx, cell.index, cell.line)}
                        </div>
                      {:else}
                        <div class="bg-bg-secondary/60 {side === 0 ? 'border-r border-border' : ''}"></div>
                      {/if}
                    {/each}
                  </div>
                {/each}
              {:else}
                {#each lines as line, lineIdx}
                  <div
                    class="flex px-1"
                    class:bg-diff-add-bg={line.kind === "add"}
                    class:bg-diff-remove-bg={line.kind === "remove"}
                    class:selected-line={isSelected(fileIdx, hunkIdx, lineIdx)}
                  >
                    {@render gutter(fileIdx, hunkIdx, lineIdx, hunk.lines, actions.length > 0, [line.old_line_no, line.new_line_no])}
                    <span
                      class="w-4 shrink-0 select-none text-center"
                      class:text-diff-add={line.kind === "add"}
                      class:text-diff-remove={line.kind === "remove"}
                    >{line.kind === "add" ? "+" : line.kind === "remove" ? "-" : " "}</span>
                    {@render code(fileIdx, hunkIdx, lineIdx, line)}
                  </div>
                {/each}
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {/each}

  {#if truncated}
    <button
      onclick={() => (showAll = true)}
      class="w-full rounded border border-border py-1.5 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary"
    >
      {i18n.t.showFullDiff(totalLines)}
    </button>
  {/if}
</div>

{#if confirmDiscard}
  <ConfirmDialog
    title={i18n.t.discardHunkTitle}
    message={i18n.t.discardHunkMessage}
    confirmLabel={i18n.t.discardChanges}
    onconfirm={() => {
      const c = confirmDiscard!;
      confirmDiscard = null;
      execute("discard", c.header, c.lines);
    }}
    oncancel={() => (confirmDiscard = null)}
  />
{/if}

<style>
  .word-add {
    background-color: color-mix(in srgb, var(--color-diff-add) 35%, transparent);
    border-radius: 2px;
  }
  .word-remove {
    background-color: color-mix(in srgb, var(--color-diff-remove) 35%, transparent);
    border-radius: 2px;
  }
  .search-hit {
    outline: 1px solid rgb(250 204 21 / 0.9);
    background-color: rgb(250 204 21 / 0.25);
    border-radius: 2px;
  }
  .selected-line {
    box-shadow: inset 3px 0 0 var(--color-accent);
    background-color: color-mix(in srgb, var(--color-accent) 18%, transparent) !important;
  }
</style>
