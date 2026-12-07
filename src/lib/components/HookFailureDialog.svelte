<script lang="ts">
  import { untrack } from "svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { X, ShieldAlert, Copy, Loader2 } from "lucide-svelte";

  /** What a pre-commit or commit-msg hook printed when it refused a commit. */
  const failure = untrack(() => uiStore.hookFailure!);
  let busy = $state(false);
  let closeButton = $state<HTMLButtonElement | null>(null);

  $effect(() => closeButton?.focus());

  async function skip() {
    busy = true;
    try {
      await failure.skip();
    } finally {
      busy = false;
      uiStore.hookFailure = null;
    }
  }

  async function copy() {
    await navigator.clipboard.writeText(failure.output);
    toastStore.success(i18n.t.hookCopied);
  }

  function close() {
    if (!busy) uiStore.hookFailure = null;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
  <div
    role="dialog"
    aria-label={failure.amend ? i18n.t.hookFailedAmendTitle : i18n.t.hookFailedTitle}
    data-hook-failure
    class="flex max-h-[85vh] w-[680px] max-w-[95vw] flex-col rounded-lg border border-border bg-bg-secondary shadow-2xl"
  >
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <div class="flex items-center gap-2">
        <ShieldAlert size={16} class="text-yellow-400" />
        <span class="text-sm font-semibold text-text-primary">{failure.amend ? i18n.t.hookFailedAmendTitle : i18n.t.hookFailedTitle}</span>
      </div>
      <button onclick={close} aria-label={i18n.t.close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="flex min-h-0 flex-col gap-2 px-4 py-3">
      {#if failure.output}
        <pre
          data-hook-output
          class="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words rounded border border-border bg-bg-primary p-2 font-mono text-[11px] leading-relaxed text-text-primary select-text">{failure.output}</pre>
      {:else}
        <p data-hook-output class="text-xs text-text-muted">{i18n.t.hookFailedNoOutput}</p>
      {/if}
      <p class="text-[11px] text-text-secondary">{i18n.t.hookFailedHint}</p>
    </div>

    <div class="flex items-center justify-between gap-2 border-t border-border px-4 py-2">
      <button
        onclick={copy}
        disabled={!failure.output}
        class="flex items-center gap-1 rounded px-2 py-1 text-xs text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
      >
        <Copy size={12} />
        {i18n.t.hookCopy}
      </button>
      <div class="flex gap-2">
        <button bind:this={closeButton} onclick={close} class="rounded px-3 py-1 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.close}</button>
        <button
          onclick={skip}
          disabled={busy}
          data-hook-skip
          class="flex items-center gap-1 rounded border border-yellow-500/50 px-3 py-1 text-xs font-medium text-yellow-300 hover:bg-yellow-500/10 disabled:opacity-40"
        >
          {#if busy}<Loader2 size={12} class="animate-spin" />{/if}
          {failure.amend ? i18n.t.hookSkipAmend : i18n.t.hookSkip}
        </button>
      </div>
    </div>
  </div>
</div>
