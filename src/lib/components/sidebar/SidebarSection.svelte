<script lang="ts">
  import { ChevronDown, ChevronRight } from "lucide-svelte";
  import type { Snippet } from "svelte";

  let {
    title,
    count = 0,
    children,
    actions,
  }: { title: string; count?: number; children: Snippet; actions?: Snippet } = $props();
  let expanded = $state(true);
</script>

<div class="group relative border-b border-border">
  {#if actions}
    <div class="absolute right-2 top-1 z-10 flex items-center opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
      {@render actions()}
    </div>
  {/if}
  <button
    onclick={() => (expanded = !expanded)}
    class="flex w-full items-center gap-1 px-3 py-1.5 text-xs font-semibold uppercase tracking-wider text-text-muted transition-colors hover:bg-bg-hover"
  >
    {#if expanded}
      <ChevronDown size={14} />
    {:else}
      <ChevronRight size={14} />
    {/if}
    <span class="flex-1 text-left">{title}</span>
    {#if count > 0}
      <span class="text-text-muted" class:group-hover:invisible={!!actions}>{count}</span>
    {/if}
  </button>

  {#if expanded}
    <div class="pb-1">
      {@render children()}
    </div>
  {/if}
</div>
