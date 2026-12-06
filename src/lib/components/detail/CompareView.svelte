<script lang="ts">
  import type { CompareState } from "$lib/types";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { relativeTime } from "$lib/utils/time";
  import { swapCompare, setCompareMode } from "$lib/services/repo-actions";
  import { GitCompareArrows, ArrowLeftRight, X, Loader2 } from "lucide-svelte";

  let { compare }: { compare: CompareState } = $props();

  let r = $derived(compare.result);

  function close() {
    const repo = repoStore.activeRepo;
    if (repo) repo.compare = null;
  }
</script>

<div data-compare class="border-b border-border p-3">
  <div class="mb-2 flex items-center gap-2">
    <GitCompareArrows size={14} class="shrink-0 text-accent" />
    <span data-compare-from class="min-w-0 truncate font-mono text-xs text-text-primary" title={compare.from}>{compare.fromLabel}</span>
    <button
      data-compare-swap
      onclick={swapCompare}
      disabled={compare.loading}
      title={i18n.t.compareSwap}
      aria-label={i18n.t.compareSwap}
      class="shrink-0 rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
    ><ArrowLeftRight size={12} /></button>
    <span data-compare-to class="min-w-0 truncate font-mono text-xs text-accent" title={compare.to}>{compare.toLabel}</span>
    <div class="flex-1"></div>
    {#if compare.loading}
      <Loader2 size={12} class="shrink-0 animate-spin text-text-muted" />
    {/if}
    <button
      onclick={close}
      title={i18n.t.close}
      aria-label={i18n.t.close}
      class="shrink-0 rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
    ><X size={12} /></button>
  </div>

  <div class="mb-1.5 flex w-fit overflow-hidden rounded border border-border text-[11px]" role="group">
    <button
      data-compare-mode="since"
      onclick={() => setCompareMode(true)}
      class="px-2 py-0.5 {compare.sinceBase ? 'bg-accent/20 text-accent' : 'text-text-secondary hover:bg-bg-hover'}"
      aria-pressed={compare.sinceBase}
    >{i18n.t.compareSinceBase}</button>
    <button
      data-compare-mode="direct"
      onclick={() => setCompareMode(false)}
      class="border-l border-border px-2 py-0.5 {!compare.sinceBase ? 'bg-accent/20 text-accent' : 'text-text-secondary hover:bg-bg-hover'}"
      aria-pressed={!compare.sinceBase}
    >{i18n.t.compareDirect}</button>
  </div>
  <p class="mb-2 text-[11px] text-text-muted">
    {compare.sinceBase
      ? i18n.t.compareSinceBaseHint(compare.fromLabel, compare.toLabel)
      : i18n.t.compareDirectHint(compare.fromLabel, compare.toLabel)}
  </p>

  {#if compare.error}
    <p class="whitespace-pre-wrap text-xs text-diff-remove">{compare.error}</p>
  {:else if r}
    <div data-compare-counts class="mb-1 flex flex-wrap gap-x-3 text-xs text-text-secondary">
      <span>{i18n.t.compareOnlyIn(r.ahead_count, compare.toLabel)}</span>
      <span>{i18n.t.compareOnlyIn(r.behind_count, compare.fromLabel)}</span>
      {#if !r.base}
        <span class="text-yellow-400">{i18n.t.compareNoBase}</span>
      {/if}
    </div>
    {#if r.ahead.length > 0}
      <div class="max-h-48 overflow-y-auto rounded border border-border">
        {#each r.ahead as c (c.oid)}
          <button
            data-compare-commit={c.short_oid}
            onclick={() => uiStore.revealCommit(c.oid)}
            class="flex w-full items-center gap-2 border-b border-border px-2 py-1 text-left text-xs last:border-b-0 hover:bg-bg-hover"
          >
            <span class="shrink-0 font-mono text-accent">{c.short_oid}</span>
            <span class="min-w-0 flex-1 truncate text-text-primary">{c.subject}</span>
            <span class="hidden shrink-0 text-[11px] text-text-muted sm:inline">{c.author_name} · {relativeTime(c.timestamp, i18n.t)}</span>
          </button>
        {/each}
        {#if r.ahead_count > r.ahead.length}
          <div class="px-2 py-1 text-[11px] text-text-muted">{i18n.t.compareMore(r.ahead_count - r.ahead.length)}</div>
        {/if}
      </div>
    {/if}
    {#if r.diff.files.length === 0}
      <p data-compare-same class="mt-2 text-xs text-text-muted">{i18n.t.compareSame}</p>
    {/if}
  {/if}
</div>
