<script lang="ts">
  import { mergeForecast } from "$lib/services/git";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import type { MergeForecast } from "$lib/types";
  import { AlertTriangle, CheckCircle2, Loader2 } from "lucide-svelte";

  /** What merging `theirs` into `ours` would do, told before doing it. */
  let { ours, theirs, compact = false }: { ours: string; theirs: string; compact?: boolean } = $props();

  let forecast = $state<MergeForecast | null>(null);
  let loading = $state(false);

  $effect(() => {
    const path = repoStore.activeRepo?.repoPath;
    // Re-asked when the branches move too.
    void repoStore.activeRepo?.commitGraph?.version;
    forecast = null;
    if (!path || !ours || !theirs || ours === theirs) return;
    let stale = false;
    loading = true;
    mergeForecast(path, ours, theirs)
      .then((f) => !stale && (forecast = f))
      .catch(() => {})
      .finally(() => !stale && (loading = false));
    return () => {
      stale = true;
    };
  });

  const SHOWN = 5;
</script>

{#if loading && !forecast}
  <div class="flex items-center gap-1.5 text-xs text-text-muted" class:px-3={compact} class:py-1={compact}>
    <Loader2 size={12} class="animate-spin" /> {i18n.t.forecastChecking}
  </div>
{:else if forecast}
  {@const n = forecast.conflicts.length}
  <div
    data-merge-forecast={n > 0 ? "conflicts" : forecast.up_to_date ? "up-to-date" : "clean"}
    class="text-xs {compact ? 'px-3 py-1' : 'rounded border px-3 py-2'}"
    class:border-yellow-400={!compact && n > 0}
    class:border-border={!compact && n === 0}
  >
    {#if n > 0}
      <div class="flex items-center gap-1.5 text-yellow-300">
        <AlertTriangle size={12} class="shrink-0" />
        <span>{i18n.t.forecastConflicts(n)}</span>
      </div>
      {#if !compact}
        <ul class="ml-5 mt-1 space-y-0.5 font-mono text-[11px] text-text-secondary">
          {#each forecast.conflicts.slice(0, SHOWN) as f}<li data-forecast-file class="truncate" title={f}>{f}</li>{/each}
          {#if n > SHOWN}<li class="font-sans text-text-muted">{i18n.t.forecastMore(n - SHOWN)}</li>{/if}
        </ul>
      {:else}
        <div class="ml-5 truncate font-mono text-[10px] text-text-muted" title={forecast.conflicts.join("\n")}>
          {forecast.conflicts.slice(0, 3).join(", ")}{n > 3 ? "…" : ""}
        </div>
      {/if}
    {:else}
      <div class="flex items-center gap-1.5 text-diff-add">
        <CheckCircle2 size={12} class="shrink-0" />
        <span>
          {forecast.up_to_date ? i18n.t.forecastUpToDate : forecast.fast_forward ? i18n.t.forecastFastForward : i18n.t.forecastClean}
        </span>
      </div>
    {/if}
  </div>
{/if}
