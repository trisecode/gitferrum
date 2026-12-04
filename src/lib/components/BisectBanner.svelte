<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { markBisect, stopBisect } from "$lib/services/repo-tools";
  import type { BisectTerm } from "$lib/types";
  import { Crosshair, ThumbsUp, ThumbsDown, SkipForward, Square, Eye } from "lucide-svelte";

  let st = $derived(repoStore.activeRepo?.bisect ?? null);
  let busy = $state(false);

  let culpritNode = $derived(
    st?.culprit ? (repoStore.commitGraph?.nodes.find((n) => n.oid === st.culprit) ?? null) : null,
  );
  let currentNode = $derived(
    st?.current ? (repoStore.commitGraph?.nodes.find((n) => n.oid === st.current) ?? null) : null,
  );
  let waitingForGood = $derived(!!st && !st.culprit && st.good.length === 0);

  async function mark(term: BisectTerm) {
    if (busy) return;
    busy = true;
    try {
      await markBisect(term);
    } finally {
      busy = false;
    }
  }

  async function stop() {
    if (busy) return;
    busy = true;
    try {
      await stopBisect();
    } finally {
      busy = false;
    }
  }

  const btn =
    "flex items-center gap-1 rounded px-2 py-0.5 font-medium transition-colors disabled:opacity-40";
</script>

{#if st}
  <div data-bisect class="flex items-center gap-2 border-b border-accent/30 bg-accent/10 px-3 py-1.5 text-xs">
    <Crosshair size={14} class="shrink-0 text-accent" />
    {#if st.culprit}
      <span class="font-semibold text-text-primary">{i18n.t.bisectFound}</span>
      <span data-bisect-culprit class="min-w-0 truncate">
        <span class="font-mono text-accent">{st.culprit.slice(0, 7)}</span>
        {#if culpritNode}<span class="text-text-secondary"> {culpritNode.message}</span>{/if}
      </span>
      <div class="flex-1"></div>
      <button
        onclick={() => st?.culprit && (uiStore.revealRequest = { oid: st.culprit, seq: Date.now() })}
        class="{btn} text-text-primary hover:bg-bg-hover"
      >
        <Eye size={11} /> {i18n.t.bisectShow}
      </button>
    {:else}
      <span class="font-semibold text-text-primary">{i18n.t.bisecting}</span>
      <span class="min-w-0 truncate text-text-secondary">
        {#if st.only_skipped_left}
          {i18n.t.bisectOnlySkipped}
        {:else if waitingForGood}
          {i18n.t.bisectNeedsGood}
        {:else}
          {#if st.remaining !== null}{i18n.t.bisectRemaining(st.remaining, st.steps ?? 0)} · {/if}
          {i18n.t.bisectTesting}
          <span class="font-mono text-accent">{st.current?.slice(0, 7)}</span>
          {#if currentNode}{currentNode.message}{/if}
        {/if}
      </span>
      <div class="flex-1"></div>
      {#if !waitingForGood && !st.only_skipped_left}
        <button onclick={() => mark("good")} disabled={busy} class="{btn} bg-diff-add/20 text-diff-add hover:bg-diff-add/30">
          <ThumbsUp size={11} /> {i18n.t.bisectGood}
        </button>
        <button onclick={() => mark("bad")} disabled={busy} class="{btn} bg-diff-remove/20 text-diff-remove hover:bg-diff-remove/30">
          <ThumbsDown size={11} /> {i18n.t.bisectBad}
        </button>
        <button onclick={() => mark("skip")} disabled={busy} class="{btn} text-text-secondary hover:bg-bg-hover">
          <SkipForward size={11} /> {i18n.t.bisectSkip}
        </button>
      {/if}
    {/if}
    <button onclick={stop} disabled={busy} class="{btn} text-text-secondary hover:bg-bg-hover hover:text-text-primary">
      <Square size={11} /> {i18n.t.bisectStop}
    </button>
  </div>
{/if}
