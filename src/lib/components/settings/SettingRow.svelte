<script lang="ts">
  import type { Snippet } from "svelte";

  /** One setting: what it is on the left, its control on the right (or below when `stacked`). */
  let {
    label,
    hint,
    for: htmlFor,
    stacked = false,
    children,
  }: { label: string; hint?: string; for?: string; stacked?: boolean; children: Snippet } = $props();
</script>

<div class="px-4 py-3 {stacked ? 'space-y-2' : 'flex items-center gap-4'}">
  <div class="min-w-0 {stacked ? '' : 'flex-1'}">
    {#if htmlFor}
      <label for={htmlFor} class="text-xs font-medium text-text-primary">{label}</label>
    {:else}
      <span class="text-xs font-medium text-text-primary">{label}</span>
    {/if}
    {#if hint}<p class="mt-0.5 text-[11px] leading-snug text-text-muted">{hint}</p>{/if}
  </div>
  <div class={stacked ? "" : "w-[260px] shrink-0"}>
    {@render children()}
  </div>
</div>
