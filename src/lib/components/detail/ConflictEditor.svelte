<script lang="ts">
  import type { ConflictChoice, ConflictFile, ConflictSegment } from "$lib/types";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import {
    getConflict,
    saveConflictResolution,
    resolveConflictWith,
    markConflictResolved,
  } from "$lib/services/git";
  import { refreshRepo, openConflictEditor } from "$lib/services/repo-actions";
  import { composeResolution, conflictCount, hasConflictMarkers } from "$lib/utils/conflict";
  import { displayContent } from "$lib/utils/diff-view";
  import { resolveInMergeTool } from "$lib/services/tools";
  import { AlertTriangle, Check, RotateCcw, FileWarning, SquareArrowOutUpRight, Loader2 } from "lucide-svelte";

  type Block = Extract<ConflictSegment, { type: "conflict" }>;

  /** Context lines kept around each side of a long unchanged stretch. */
  const CONTEXT = 3;

  let repo = $derived(repoStore.activeRepo);
  let path = $derived(repo?.conflictPath ?? null);

  let file = $state<ConflictFile | null>(null);
  let loadError = $state<string | null>(null);
  let choices = $state<(ConflictChoice | null)[]>([]);
  let manual = $state<string | null>(null);
  let baseOpen = $state<Set<number>>(new Set());
  let busy = $state(false);
  /** The external merge tool is open on this file. */
  let inTool = $state(false);
  /** Bumped to read the file again (after the merge tool left it conflicted). */
  let reload = $state(0);

  $effect(() => {
    void reload;
    const p = path;
    const r = repo;
    file = null;
    loadError = null;
    manual = null;
    baseOpen = new Set();
    if (!p || !r) return;
    getConflict(r.repoPath, p)
      .then((f) => {
        if (repo?.conflictPath !== p) return;
        file = f;
        choices = new Array(conflictCount(f.segments)).fill(null);
      })
      .catch((e) => (loadError = String(e)));
  });

  let total = $derived(file ? conflictCount(file.segments) : 0);
  let undecided = $derived(choices.filter((c) => c === null).length);
  let composed = $derived(file ? composeResolution(file.segments, choices, file.ends_with_newline) : null);

  /** Result text: composed choices, with undecided blocks still in markers. */
  let preview = $derived.by(() => {
    if (!file) return "";
    if (composed !== null) return composed;
    const out: string[] = [];
    let k = 0;
    for (const seg of file.segments) {
      if (seg.type === "common") {
        out.push(...seg.lines);
        continue;
      }
      const choice = choices[k++];
      if (choice === "ours") out.push(...seg.ours);
      else if (choice === "theirs") out.push(...seg.theirs);
      else if (choice === "both") out.push(...seg.ours, ...seg.theirs);
      else if (choice === "both-reversed") out.push(...seg.theirs, ...seg.ours);
      else out.push("<<<<<<< current", ...seg.ours, "=======", ...seg.theirs, ">>>>>>> incoming");
    }
    return out.join("\n") + (file.ends_with_newline ? "\n" : "");
  });

  let result = $derived(manual ?? preview);
  let canSave = $derived(!!file && !busy && !hasConflictMarkers(result));

  const choiceButtons: { value: ConflictChoice; label: () => string }[] = [
    { value: "ours", label: () => i18n.t.useCurrent },
    { value: "theirs", label: () => i18n.t.useIncoming },
    { value: "both", label: () => i18n.t.useBoth },
    { value: "both-reversed", label: () => i18n.t.useBothReversed },
  ];

  function choose(k: number, value: ConflictChoice) {
    choices[k] = choices[k] === value ? null : value;
    manual = null;
  }

  function toggleBase(k: number) {
    const next = new Set(baseOpen);
    next.has(k) ? next.delete(k) : next.add(k);
    baseOpen = next;
  }

  /** Collapse long unchanged stretches, keeping context near conflicts. */
  function visibleCommon(lines: string[], first: boolean, last: boolean) {
    const head = first ? 0 : CONTEXT;
    const tail = last ? 0 : CONTEXT;
    if (lines.length <= head + tail + 1) return { before: lines, hidden: 0, after: [] as string[] };
    return {
      before: lines.slice(0, head),
      hidden: lines.length - head - tail,
      after: lines.slice(lines.length - tail),
    };
  }

  async function afterResolved(resolvedPath: string) {
    toastStore.success(i18n.t.conflictResolved(resolvedPath));
    await refreshRepo();
    const left = repoStore.activeRepo?.status?.conflicted ?? [];
    if (left.length > 0) {
      openConflictEditor(left[0]);
    } else {
      if (repoStore.activeRepo) repoStore.activeRepo.conflictPath = null;
      uiStore.detailPaneOpen = false;
      uiStore.changesPanelOpen = true;
      toastStore.success(i18n.t.allConflictsResolved);
    }
  }

  async function act(fn: () => Promise<void>) {
    if (!repo || !path || busy) return;
    const p = path;
    busy = true;
    try {
      await fn();
      await afterResolved(p);
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      busy = false;
    }
  }

  async function mergeTool() {
    if (!repo || !path || busy) return;
    const p = path;
    busy = inTool = true;
    try {
      if (await resolveInMergeTool(p)) await afterResolved(p);
      else reload++;
    } finally {
      busy = inTool = false;
    }
  }

  const save = () => act(() => saveConflictResolution(repo!.repoPath, path!, result));
  const takeSide = (side: "ours" | "theirs") => act(() => resolveConflictWith(repo!.repoPath, path!, side));
  const markAsIs = () => act(() => markConflictResolved(repo!.repoPath, path!));
</script>

{#snippet code(lines: string[], tint: string)}
  {#if lines.length === 0}
    <div class="px-2 py-1 italic text-text-muted">∅</div>
  {:else}
    <div class="font-mono text-xs leading-5 {tint}">
      {#each lines as line}
        <div class="whitespace-pre-wrap break-all px-2 text-text-primary">{displayContent(line) || " "}</div>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="flex flex-col gap-3 p-3">
  <div class="flex items-start gap-2">
    <FileWarning size={16} class="mt-0.5 shrink-0 text-diff-remove" />
    <div class="min-w-0 flex-1">
      <div class="truncate font-mono text-xs text-text-primary">{path}</div>
      {#if repo?.operation === "rebase"}
        <div class="mt-1 text-[11px] text-text-muted">{i18n.t.rebaseSidesHint}</div>
      {/if}
    </div>
    <button
      onclick={mergeTool}
      disabled={busy}
      title={i18n.t.openMergeTool}
      class="flex shrink-0 items-center gap-1 rounded border border-border px-2 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
    >
      {#if inTool}<Loader2 size={11} class="animate-spin" />{:else}<SquareArrowOutUpRight size={11} />{/if}
      {inTool ? i18n.t.mergeToolWaiting : i18n.t.openMergeTool}
    </button>
  </div>

  {#if loadError}
    <div class="rounded border border-diff-remove/40 bg-diff-remove-bg px-3 py-2 text-xs text-diff-remove">{loadError}</div>
  {:else if !file}
    <div class="py-6 text-center text-xs text-text-muted">{i18n.t.loading}</div>
  {:else if file.kind !== "text"}
    <div class="rounded border border-border bg-bg-tertiary px-3 py-3 text-xs text-text-secondary">
      {file.kind === "deleted-by-us"
        ? i18n.t.deletedByUsMessage
        : file.kind === "deleted-by-them"
          ? i18n.t.deletedByThemMessage
          : i18n.t.binaryConflictMessage}
    </div>
    <div class="flex gap-2">
      <button disabled={busy} onclick={() => takeSide("ours")} class="flex-1 rounded border border-sky-400/50 px-3 py-1.5 text-xs text-sky-300 hover:bg-sky-400/10 disabled:opacity-40">
        {i18n.t.keepCurrent}
      </button>
      <button disabled={busy} onclick={() => takeSide("theirs")} class="flex-1 rounded border border-violet-400/50 px-3 py-1.5 text-xs text-violet-300 hover:bg-violet-400/10 disabled:opacity-40">
        {i18n.t.keepIncoming}
      </button>
    </div>
  {:else}
    <!-- Whole-file shortcuts -->
    <div class="flex flex-wrap items-center gap-1.5 text-[11px]">
      <button disabled={busy} onclick={() => takeSide("ours")} class="rounded border border-sky-400/40 px-2 py-0.5 text-sky-300 hover:bg-sky-400/10 disabled:opacity-40">{i18n.t.takeAllCurrent}</button>
      <button disabled={busy} onclick={() => takeSide("theirs")} class="rounded border border-violet-400/40 px-2 py-0.5 text-violet-300 hover:bg-violet-400/10 disabled:opacity-40">{i18n.t.takeAllIncoming}</button>
      <button disabled={busy} onclick={markAsIs} class="rounded border border-border px-2 py-0.5 text-text-secondary hover:bg-bg-hover disabled:opacity-40">{i18n.t.markResolvedAsIs}</button>
    </div>

    <!-- Segments -->
    <div class="overflow-hidden rounded border border-border">
      {#each file.segments as seg, i}
        {#if seg.type === "common"}
          {@const v = visibleCommon(seg.lines, i === 0, i === file.segments.length - 1)}
          <div class="bg-bg-primary/40 opacity-70">
            {@render code(v.before, "")}
            {#if v.hidden > 0}
              <div class="border-y border-border/60 px-2 py-0.5 text-center text-[10px] text-text-muted">{i18n.t.unchangedLines(v.hidden)}</div>
            {/if}
            {@render code(v.after, "")}
          </div>
        {:else}
          {@const k = file.segments.slice(0, i).filter((s) => s.type === "conflict").length}
          {@const block = seg as Block}
          <div class="border-y-2 border-yellow-400/40">
            <div class="flex flex-wrap items-center gap-1 bg-bg-tertiary px-2 py-1">
              <span class="mr-1 text-[10px] font-semibold uppercase tracking-wider" class:text-yellow-400={choices[k] === null} class:text-diff-add={choices[k] !== null}>
                {i18n.t.conflictN(k + 1, total)}
              </span>
              {#each choiceButtons as b}
                <button
                  onclick={() => choose(k, b.value)}
                  class="rounded px-1.5 py-0.5 text-[10px] transition-colors"
                  class:bg-accent={choices[k] === b.value}
                  class:text-white={choices[k] === b.value}
                  class:text-text-secondary={choices[k] !== b.value}
                  class:hover:bg-bg-hover={choices[k] !== b.value}
                >{b.label()}</button>
              {/each}
              <div class="flex-1"></div>
              <button onclick={() => toggleBase(k)} class="text-[10px] text-text-muted hover:text-text-primary">
                {baseOpen.has(k) ? i18n.t.hideBase : i18n.t.showBase}
              </button>
            </div>
            <div class="grid grid-cols-2">
              <div class="min-w-0 border-r border-border">
                <div class="bg-sky-400/10 px-2 py-0.5 text-[10px] font-semibold text-sky-300">{i18n.t.currentSide}</div>
                {@render code(block.ours, "bg-sky-400/5")}
              </div>
              <div class="min-w-0">
                <div class="bg-violet-400/10 px-2 py-0.5 text-[10px] font-semibold text-violet-300">{i18n.t.incomingSide}</div>
                {@render code(block.theirs, "bg-violet-400/5")}
              </div>
            </div>
            {#if baseOpen.has(k)}
              <div class="border-t border-border">
                <div class="bg-bg-tertiary px-2 py-0.5 text-[10px] font-semibold text-text-muted">{i18n.t.baseSide}</div>
                {@render code(block.base, "")}
              </div>
            {/if}
          </div>
        {/if}
      {/each}
    </div>

    <!-- Result -->
    <div>
      <div class="mb-1 flex items-center gap-2 text-[11px]">
        <span class="font-semibold uppercase tracking-wider text-text-muted">{i18n.t.resultLabel}</span>
        {#if manual !== null}
          <span class="text-yellow-400">({i18n.t.resultEdited})</span>
          <button onclick={() => (manual = null)} class="flex items-center gap-1 text-text-muted hover:text-text-primary">
            <RotateCcw size={10} /> {i18n.t.resetResult}
          </button>
        {/if}
        <div class="flex-1"></div>
        {#if undecided > 0 && manual === null}
          <span class="flex items-center gap-1 text-yellow-400"><AlertTriangle size={11} /> {i18n.t.blocksLeft(undecided)}</span>
        {/if}
      </div>
      <textarea
        value={result}
        oninput={(e) => (manual = (e.currentTarget as HTMLTextAreaElement).value)}
        spellcheck="false"
        rows={14}
        class="w-full resize-y rounded border border-border bg-bg-primary px-2 py-1.5 font-mono text-xs leading-5 text-text-primary focus:border-accent focus:outline-none"
      ></textarea>
      <button
        onclick={save}
        disabled={!canSave}
        class="mt-2 flex w-full items-center justify-center gap-1 rounded bg-accent px-3 py-1.5 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-40"
      >
        <Check size={13} /> {i18n.t.saveResolution}
      </button>
    </div>
  {/if}
</div>
