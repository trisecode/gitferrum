<script lang="ts">
  import { getReflog, gitAction } from "$lib/services/git";
  import { refreshRepo } from "$lib/services/repo-actions";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { relativeTime } from "$lib/utils/time";
  import type { ReflogEntry } from "$lib/types";
  import { X, History, Eye, GitBranchPlus, LogIn, Copy } from "lucide-svelte";

  let repo = $derived(repoStore.activeRepo);
  let refname = $state("HEAD");
  let entries = $state<ReflogEntry[] | null>(null);
  let error = $state<string | null>(null);

  let refs = $derived(["HEAD", ...(repo?.branches ?? []).filter((b) => b.kind === "localbranch").map((b) => b.name)]);

  $effect(() => {
    const path = repo?.repoPath;
    const name = refname;
    // Reload when HEAD moves while the dialog is open.
    void repo?.head;
    if (!path) return;
    let stale = false;
    getReflog(path, name, 500)
      .then((e) => !stale && ((entries = e), (error = null)))
      .catch((e) => !stale && (error = String(e)));
    return () => {
      stale = true;
    };
  });

  /** Graph rows loaded right now (unreachable commits never are). */
  let inGraph = $derived(new Set(repo?.commitGraph?.nodes.map((n) => n.oid) ?? []));

  function close() {
    uiStore.reflogOpen = false;
  }

  function show(e: ReflogEntry) {
    uiStore.revealRequest = { oid: e.oid, seq: Date.now() };
    close();
  }

  function createBranch(e: ReflogEntry) {
    uiStore.createBranch = { startPoint: e.oid, label: e.short_oid };
  }

  async function checkout(e: ReflogEntry) {
    if (!repo) return;
    try {
      await gitAction(repo.repoPath, "checkout_detached", { refName: e.oid });
      await refreshRepo(repo);
    } catch (err) {
      toastStore.error(String(err));
    }
  }

  const actionClass = (a: string) =>
    a.startsWith("reset")
      ? "text-diff-remove"
      : a.startsWith("rebase")
        ? "text-yellow-400"
        : a.startsWith("checkout")
          ? "text-accent"
          : a.startsWith("commit")
            ? "text-diff-add"
            : "text-text-secondary";
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    role="dialog"
    aria-label={i18n.t.reflog}
    tabindex="-1"
    class="flex max-h-[80vh] w-[760px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="flex items-center gap-3 border-b border-border px-4 py-2">
      <History size={14} class="text-accent" />
      <span class="text-sm font-semibold text-text-primary">{i18n.t.reflog}</span>
      <select
        bind:value={refname}
        aria-label={i18n.t.reflogRef}
        class="ml-2 rounded border border-border bg-bg-primary px-2 py-0.5 text-xs text-text-primary focus:border-accent focus:outline-none"
      >
        {#each refs as r}<option value={r}>{r}</option>{/each}
      </select>
      <span class="flex-1"></span>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>
    <p class="border-b border-border px-4 py-2 text-xs text-text-muted">{i18n.t.reflogHint}</p>

    <div class="flex-1 overflow-y-auto">
      {#if error}
        <p class="p-4 text-xs text-diff-remove">{error}</p>
      {:else if entries && entries.length === 0}
        <p class="p-4 text-xs text-text-muted">{i18n.t.reflogEmpty}</p>
      {:else if entries}
        {#each entries as e (e.selector)}
          <div
            data-reflog={e.selector}
            class="group/rl flex items-center gap-2 border-b border-border/50 px-4 py-1.5 text-xs hover:bg-bg-hover"
          >
            <span class="w-[64px] shrink-0 font-mono text-accent">{e.short_oid}</span>
            <span class="w-[110px] shrink-0 truncate font-medium {actionClass(e.action)}" title={e.action}>{e.action}</span>
            <span class="min-w-0 flex-1 truncate text-text-primary" title={e.message}>
              {e.subject}
              {#if e.message && e.message !== e.subject}<span class="text-text-muted"> — {e.message}</span>{/if}
            </span>
            {#if e.unreachable}
              <span class="shrink-0 rounded bg-yellow-400/20 px-1.5 text-[10px] font-semibold text-yellow-400" title={i18n.t.reflogLostHint}>
                {i18n.t.reflogLost}
              </span>
            {/if}
            <span class="w-[70px] shrink-0 text-right text-text-muted">{relativeTime(e.timestamp, i18n.t)}</span>
            <span class="flex w-[88px] shrink-0 justify-end gap-0.5 opacity-0 group-hover/rl:opacity-100 focus-within:opacity-100">
              <button
                onclick={() => show(e)}
                disabled={!inGraph.has(e.oid) && e.unreachable}
                title={inGraph.has(e.oid) || !e.unreachable ? i18n.t.reflogShow : i18n.t.reflogNotInGraph}
                aria-label={i18n.t.reflogShow}
                class="rounded p-1 text-text-muted hover:text-accent disabled:opacity-30"
              ><Eye size={12} /></button>
              <button onclick={() => createBranch(e)} title={i18n.t.reflogCreateBranch} aria-label={i18n.t.reflogCreateBranch} class="rounded p-1 text-text-muted hover:text-accent">
                <GitBranchPlus size={12} />
              </button>
              <button onclick={() => checkout(e)} title={i18n.t.reflogCheckout} aria-label={i18n.t.reflogCheckout} class="rounded p-1 text-text-muted hover:text-accent">
                <LogIn size={12} />
              </button>
              <button onclick={() => navigator.clipboard.writeText(e.oid)} title={i18n.t.copySha} aria-label={i18n.t.copySha} class="rounded p-1 text-text-muted hover:text-accent">
                <Copy size={12} />
              </button>
            </span>
          </div>
        {/each}
      {/if}
    </div>
  </div>
</div>
