<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { setGraphFilter } from "$lib/services/repo-actions";
  import { EMPTY_FILTER, isFiltered } from "$lib/utils/graph-filter";
  import type { GraphFilter } from "$lib/types";
  import { X, Filter, Crosshair, EyeOff } from "lucide-svelte";

  let filter = $derived(repoStore.activeRepo?.graphFilter ?? EMPTY_FILTER);
  let author = $state(repoStore.activeRepo?.graphFilter.author ?? "");
  let authorTimer: ReturnType<typeof setTimeout> | undefined;

  function update(patch: Partial<GraphFilter>) {
    const repo = repoStore.activeRepo;
    if (repo) setGraphFilter(repo, { ...repo.graphFilter, ...patch });
  }

  function onAuthorInput() {
    clearTimeout(authorTimer);
    authorTimer = setTimeout(() => update({ author: author.trim() || null }), 300);
  }

  /** yyyy-mm-dd (local) ↔ Unix seconds at the start / end of that day. */
  function toDay(ts: number | null): string {
    if (ts === null) return "";
    const d = new Date(ts * 1000);
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }
  function fromDay(value: string, endOfDay: boolean): number | null {
    if (!value) return null;
    const [y, m, d] = value.split("-").map(Number);
    const date = endOfDay ? new Date(y, m - 1, d, 23, 59, 59) : new Date(y, m - 1, d, 0, 0, 0);
    return Math.floor(date.getTime() / 1000);
  }

  const short = (ref: string) => ref.replace(/^refs\/(heads|remotes|tags)\//, "");

  function clearAll() {
    author = "";
    const repo = repoStore.activeRepo;
    if (repo) setGraphFilter(repo, { ...EMPTY_FILTER });
  }
</script>

<div class="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-border bg-bg-secondary px-3 py-1.5 text-xs" role="search" aria-label={i18n.t.filterGraph}>
  <Filter size={13} class="shrink-0 text-text-muted" />

  <input
    bind:value={author}
    oninput={onAuthorInput}
    placeholder={i18n.t.filterAuthorPlaceholder}
    aria-label={i18n.t.filterAuthor}
    spellcheck="false"
    class="w-[160px] rounded border border-border bg-bg-primary px-2 py-0.5 text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
  />

  <label class="flex cursor-pointer items-center gap-1 text-text-secondary">
    <input type="checkbox" checked={filter.mine} onchange={(e) => update({ mine: e.currentTarget.checked })} class="accent-accent h-3 w-3" />
    {i18n.t.filterMine}
  </label>

  <label class="flex items-center gap-1 text-text-secondary">
    {i18n.t.filterSince}
    <input
      type="date"
      value={toDay(filter.since)}
      onchange={(e) => update({ since: fromDay(e.currentTarget.value, false) })}
      class="rounded border border-border bg-bg-primary px-1 py-0.5 text-text-primary [color-scheme:dark] focus:border-accent focus:outline-none"
    />
  </label>
  <label class="flex items-center gap-1 text-text-secondary">
    {i18n.t.filterUntil}
    <input
      type="date"
      value={toDay(filter.until)}
      onchange={(e) => update({ until: fromDay(e.currentTarget.value, true) })}
      class="rounded border border-border bg-bg-primary px-1 py-0.5 text-text-primary [color-scheme:dark] focus:border-accent focus:outline-none"
    />
  </label>

  {#if filter.solo.length > 0}
    <span class="flex items-center gap-1 rounded bg-accent/15 px-1.5 py-0.5 text-accent">
      <Crosshair size={11} />
      {i18n.t.filterSoloing(filter.solo.map(short).join(", "))}
      <button onclick={() => update({ solo: [] })} aria-label={i18n.t.filterShowAllBranches} title={i18n.t.filterShowAllBranches} class="hover:text-text-primary"><X size={11} /></button>
    </span>
  {/if}
  {#if filter.hidden.length > 0}
    <span class="flex items-center gap-1 rounded bg-bg-tertiary px-1.5 py-0.5 text-text-secondary" title={filter.hidden.map(short).join("\n")}>
      <EyeOff size={11} />
      {i18n.t.filterHiddenCount(filter.hidden.length)}
      <button onclick={() => update({ hidden: [] })} aria-label={i18n.t.filterShowAllBranches} title={i18n.t.filterShowAllBranches} class="hover:text-text-primary"><X size={11} /></button>
    </span>
  {/if}

  <div class="ml-auto flex items-center gap-1">
    {#if isFiltered(filter)}
      <button onclick={clearAll} class="rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary">{i18n.t.clearFilters}</button>
    {/if}
    <button onclick={() => (uiStore.filterBarOpen = false)} aria-label={i18n.t.close} title={i18n.t.close} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
      <X size={13} />
    </button>
  </div>
</div>
