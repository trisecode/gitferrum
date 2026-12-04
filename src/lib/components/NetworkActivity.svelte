<script lang="ts">
  import { networkStore } from "$lib/stores/network.svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { cancelNetwork, networkLabel } from "$lib/services/network";
  import { Loader2, X } from "lucide-svelte";

  /** Show the operation of this repository; the active one by default. */
  let { repoPath = null }: { repoPath?: string | null } = $props();

  let op = $derived(networkStore.forRepo(repoPath ?? repoStore.activeRepo?.repoPath));
</script>

{#if op}
  <div class="relative flex items-center gap-2 overflow-hidden border-b border-border bg-bg-secondary px-3 py-1 text-xs">
    <Loader2 size={12} class="shrink-0 animate-spin text-accent" />
    <span class="font-medium text-text-primary">{networkLabel(op.kind)}</span>
    {#if op.phase}
      <span class="truncate text-text-secondary">{op.phase}{op.percent !== null ? ` ${op.percent}%` : ""}</span>
    {/if}
    <div class="flex-1"></div>
    <button
      onclick={() => op && cancelNetwork(op.id)}
      disabled={op.cancelling}
      class="flex items-center gap-1 rounded px-1.5 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
    >
      <X size={11} /> {i18n.t.cancelOperation}
    </button>
    <div
      class="absolute bottom-0 left-0 h-0.5 bg-accent transition-[width] duration-200"
      class:animate-pulse={op.percent === null}
      style="width: {op.percent ?? 100}%"
    ></div>
  </div>
{/if}
