<script lang="ts">
  import { untrack } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { fixupInfo } from "$lib/services/git";
  import { fixupAction, fixupError } from "$lib/services/fixup";
  import type { FixupInfo } from "$lib/types";
  import { X, Wrench, Loader2, AlertTriangle } from "lucide-svelte";

  /** Fix up an older commit with the staged changes: a `fixup!` commit, folded in now or later. */
  const target = untrack(() => uiStore.fixupDialog!);
  let info = $state<FixupInfo | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let staged = $derived(repoStore.activeRepo?.status?.staged ?? []);

  $effect(() => {
    const path = repoStore.activeRepo?.repoPath;
    if (!path) return;
    fixupInfo(path, target.oid)
      .then((i) => (info = i))
      .catch((e) => (error = fixupError(e)));
  });

  let blocked = $derived(!info || !info.on_branch || staged.length === 0 || busy);

  async function run(apply: boolean) {
    if (blocked) return;
    busy = true;
    const ok = await fixupAction(target.oid, apply);
    busy = false;
    if (ok) uiStore.fixupDialog = null;
  }

  function close() {
    if (!busy) uiStore.fixupDialog = null;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50" onkeydown={(e) => e.key === "Escape" && close()}>
  <div role="dialog" aria-label={i18n.t.fixupTitle} class="flex w-[520px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <div class="flex items-center gap-2">
        <Wrench size={16} class="text-accent" />
        <span class="text-sm font-semibold text-text-primary">{i18n.t.fixupTitle}</span>
      </div>
      <button onclick={close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="flex flex-col gap-3 px-4 py-3 text-xs text-text-secondary">
      <div class="flex items-center gap-2 rounded border border-border bg-bg-primary px-2 py-1.5">
        <span class="font-mono text-accent">{target.shortOid}</span>
        <span class="min-w-0 flex-1 truncate text-text-primary" title={target.subject}>{target.subject}</span>
      </div>

      {#if staged.length === 0}
        <p data-fixup-nothing class="text-yellow-300">{i18n.t.fixupNothingStaged}</p>
      {:else}
        <div>
          <p class="mb-1">{i18n.t.fixupStagedGoIn(staged.length)}</p>
          <ul class="max-h-28 overflow-y-auto font-mono text-[11px] text-text-primary">
            {#each staged as f (f.path)}<li class="truncate" title={f.path}>{f.path}</li>{/each}
          </ul>
        </div>
      {/if}

      {#if error}
        <p class="text-diff-remove">{error}</p>
      {:else if !info}
        <div class="flex items-center gap-2 text-text-muted"><Loader2 size={12} class="animate-spin" /> {i18n.t.loading}</div>
      {:else if !info.on_branch}
        <p data-fixup-warning class="text-diff-remove">{i18n.t.fixupNotOnBranch}</p>
      {:else}
        {#if info.pushed}
          <p data-fixup-warning class="flex items-start gap-1.5 text-yellow-300"><AlertTriangle size={12} class="mt-0.5 shrink-0" /> {i18n.t.fixupPushed}</p>
        {/if}
        {#if info.merges}
          <p data-fixup-warning class="flex items-start gap-1.5 text-yellow-300"><AlertTriangle size={12} class="mt-0.5 shrink-0" /> {i18n.t.fixupMerges}</p>
        {/if}
        <p class="text-text-muted">{i18n.t.fixupHint}</p>
      {/if}
    </div>

    <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
      <button onclick={close} disabled={busy} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover disabled:opacity-40">{i18n.t.cancel}</button>
      <button
        onclick={() => run(false)}
        disabled={blocked}
        data-fixup-later
        class="rounded border border-border px-3 py-1.5 text-sm text-text-primary hover:bg-bg-hover disabled:opacity-40"
      >
        {i18n.t.fixupLater}
      </button>
      <button
        onclick={() => run(true)}
        disabled={blocked || !!info?.merges}
        data-fixup-now
        class="flex items-center gap-1.5 rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:opacity-90 disabled:opacity-40"
      >
        {#if busy}<Loader2 size={12} class="animate-spin" />{/if}
        {i18n.t.fixupNow}
      </button>
    </div>
  </div>
</div>
