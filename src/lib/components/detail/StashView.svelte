<script lang="ts">
  import type { StashEntry } from "$lib/types";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { relativeTime } from "$lib/utils/time";
  import { runStashAction, confirmDropStash } from "$lib/services/repo-actions";
  import { Archive, Play, Trash2, ArrowDownToLine, GitBranchPlus, X } from "lucide-svelte";

  let { stash, error }: { stash: StashEntry; error: string | null } = $props();

  function close() {
    const repo = repoStore.activeRepo;
    if (repo) repo.stashView = null;
  }
</script>

<div data-stash-view class="border-b border-border p-3">
  <div class="mb-1 flex items-center gap-2">
    <Archive size={14} class="shrink-0 text-accent" />
    <span class="font-mono text-xs text-accent">stash@&lbrace;{stash.index}&rbrace;</span>
    <div class="flex-1"></div>
    <button onclick={close} title={i18n.t.close} aria-label={i18n.t.close} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
      <X size={12} />
    </button>
  </div>
  <p class="mb-1 text-sm font-medium text-text-primary">{stash.message}</p>
  <p class="mb-2 text-xs text-text-muted">
    {[stash.branch ? i18n.t.stashMadeOn(stash.branch) : null, relativeTime(stash.timestamp, i18n.t), stash.untracked ? i18n.t.stashHasUntracked : null]
      .filter(Boolean)
      .join(" · ")}
  </p>
  <div class="flex flex-wrap gap-1.5">
    <button data-stash-view-apply onclick={() => runStashAction("apply", stash)} title={i18n.t.applyStashHint} class="flex items-center gap-1 rounded border border-border px-2 py-0.5 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary">
      <Play size={11} /> {i18n.t.applyStash}
    </button>
    <button data-stash-view-pop onclick={() => runStashAction("pop", stash)} title={i18n.t.popStashHint} class="flex items-center gap-1 rounded border border-border px-2 py-0.5 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary">
      <ArrowDownToLine size={11} /> {i18n.t.popStash}
    </button>
    <button onclick={() => (uiStore.stashBranchFor = stash)} title={i18n.t.stashToBranchHint} class="flex items-center gap-1 rounded border border-border px-2 py-0.5 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary">
      <GitBranchPlus size={11} /> {i18n.t.stashToBranch}
    </button>
    <button onclick={() => confirmDropStash(stash)} class="flex items-center gap-1 rounded border border-border px-2 py-0.5 text-xs text-diff-remove hover:bg-diff-remove-bg">
      <Trash2 size={11} /> {i18n.t.dropStash}
    </button>
  </div>
  {#if error}
    <p class="mt-2 whitespace-pre-wrap text-xs text-diff-remove">{error}</p>
  {/if}
</div>
