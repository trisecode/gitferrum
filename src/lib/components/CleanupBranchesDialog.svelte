<script lang="ts">
  import { untrack } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { staleBranches, deleteBranches, restoreBranches } from "$lib/services/git";
  import { refreshRepo } from "$lib/services/repo-actions";
  import { errorMessage } from "$lib/services/network";
  import { relativeTime } from "$lib/utils/time";
  import type { DeletedBranch, StaleBranch } from "$lib/types";
  import { X, Brush, Loader2, Undo2, AlertTriangle } from "lucide-svelte";

  let repo = $derived(repoStore.activeRepo);
  let locals = $derived((repo?.branches ?? []).filter((b) => b.kind === "localbranch").map((b) => b.name));

  let base = $state(
    untrack(() => {
      const names = (repoStore.activeRepo?.branches ?? []).filter((b) => b.kind === "localbranch").map((b) => b.name);
      return ["main", "master", "develop", "trunk"].find((b) => names.includes(b)) ?? repoStore.currentBranch ?? "";
    }),
  );
  let list = $state<StaleBranch[] | null>(null);
  let chosen = $state(new Set<string>());
  let error = $state<string | null>(null);
  let busy = $state(false);
  /** What the last delete removed, until restored or closed. */
  let deleted = $state<DeletedBranch[] | null>(null);

  $effect(() => {
    const path = repo?.repoPath;
    const b = base;
    if (!path || !b) return;
    untrack(() => load(path, b));
  });

  async function load(path: string, b: string) {
    list = null;
    error = null;
    try {
      const l = await staleBranches(path, b);
      if (b !== base) return;
      list = l;
      // Merged ones are safe to delete; a gone one may hold unmerged work.
      chosen = new Set(l.filter((s) => s.merged).map((s) => s.name));
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function toggle(name: string) {
    const next = new Set(chosen);
    if (next.has(name)) next.delete(name);
    else next.add(name);
    chosen = next;
  }

  async function remove() {
    if (!repo || !list || chosen.size === 0 || busy) return;
    busy = true;
    const targets: DeletedBranch[] = list
      .filter((s) => chosen.has(s.name))
      .map((s) => ({ name: s.name, oid: s.oid, remote: s.remote, merge: s.merge }));
    try {
      deleted = await deleteBranches(repo.repoPath, targets);
      toastStore.success(i18n.t.cleanupDeleted(deleted.length));
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      busy = false;
      await refreshRepo();
      if (repo) await load(repo.repoPath, base);
    }
  }

  async function restore() {
    if (!repo || !deleted || busy) return;
    busy = true;
    try {
      await restoreBranches(repo.repoPath, deleted);
      toastStore.success(i18n.t.cleanupRestored(deleted.length));
      deleted = null;
    } catch (e) {
      toastStore.error(errorMessage(e));
    } finally {
      busy = false;
      await refreshRepo();
      if (repo) await load(repo.repoPath, base);
    }
  }

  function close() {
    if (!busy) uiStore.cleanupBranchesOpen = false;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <div role="dialog" aria-label={i18n.t.cleanupTitle} class="flex max-h-[80vh] w-[620px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <div class="flex items-center gap-2">
        <Brush size={16} class="text-accent" />
        <span class="text-sm font-semibold text-text-primary">{i18n.t.cleanupTitle}</span>
      </div>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="flex items-center gap-2 border-b border-border px-4 py-2 text-xs text-text-secondary">
      <label for="cleanup-base">{i18n.t.cleanupMergedInto}</label>
      <select id="cleanup-base" bind:value={base} class="rounded border border-border bg-bg-primary px-2 py-1 font-mono text-text-primary focus:border-accent focus:outline-none">
        {#each locals as b}<option value={b}>{b}</option>{/each}
      </select>
      <span class="flex-1 text-right text-text-muted">{i18n.t.cleanupHint}</span>
    </div>

    {#if deleted && deleted.length > 0}
      <div data-cleanup-deleted class="flex items-center gap-2 border-b border-border bg-diff-add/10 px-4 py-2 text-xs text-text-primary">
        <span class="flex-1">{i18n.t.cleanupDeleted(deleted.length)}</span>
        <button onclick={restore} disabled={busy} data-cleanup-restore class="flex items-center gap-1 rounded border border-border px-2 py-0.5 hover:bg-bg-hover disabled:opacity-40">
          <Undo2 size={12} /> {i18n.t.cleanupRestore}
        </button>
      </div>
    {/if}

    <div class="min-h-[120px] flex-1 overflow-y-auto">
      {#if error}
        <p class="px-4 py-3 text-xs text-diff-remove">{error}</p>
      {:else if !list}
        <div class="flex items-center gap-2 px-4 py-3 text-xs text-text-muted"><Loader2 size={12} class="animate-spin" /> {i18n.t.loading}</div>
      {:else if list.length === 0}
        <p data-cleanup-empty class="px-4 py-6 text-center text-xs text-text-muted">{i18n.t.cleanupNone(base)}</p>
      {:else}
        {#each list as s (s.name)}
          <label data-cleanup-branch={s.name} class="flex cursor-pointer items-center gap-2 border-b border-border px-4 py-1.5 text-xs last:border-b-0 hover:bg-bg-hover">
            <input type="checkbox" checked={chosen.has(s.name)} onchange={() => toggle(s.name)} class="accent-accent" />
            <span class="min-w-0 shrink-0 truncate font-mono text-text-primary" title={s.name}>{s.name}</span>
            {#if s.merged}
              <span class="shrink-0 rounded bg-diff-add/15 px-1 text-[10px] text-diff-add">{i18n.t.cleanupMerged}</span>
            {/if}
            {#if s.gone}
              <span class="shrink-0 rounded bg-yellow-400/15 px-1 text-[10px] text-yellow-300" title={s.upstream ?? ""}>{i18n.t.cleanupGone}</span>
            {/if}
            {#if !s.merged}
              <span class="shrink-0 text-yellow-300" title={i18n.t.cleanupUnmergedHint(base)}><AlertTriangle size={11} /></span>
            {/if}
            <span class="min-w-0 flex-1 truncate text-text-secondary" title={s.subject}>{s.subject}</span>
            <span class="shrink-0 text-text-muted">{relativeTime(s.timestamp, i18n.t)}</span>
          </label>
        {/each}
      {/if}
    </div>

    <div class="flex items-center gap-2 border-t border-border px-4 py-2">
      {#if list && list.some((s) => !s.merged)}
        <span class="flex-1 text-[11px] text-text-muted">{i18n.t.cleanupUnmergedHint(base)}</span>
      {:else}
        <span class="flex-1"></span>
      {/if}
      <button onclick={close} disabled={busy} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover disabled:opacity-40">{i18n.t.close}</button>
      <button
        onclick={remove}
        disabled={busy || chosen.size === 0}
        data-cleanup-delete
        class="rounded bg-diff-remove px-3 py-1.5 text-sm font-medium text-white hover:opacity-90 disabled:opacity-40"
      >
        {i18n.t.cleanupDelete(chosen.size)}
      </button>
    </div>
  </div>
</div>
