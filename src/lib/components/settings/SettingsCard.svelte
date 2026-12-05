<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    description,
    actions,
    children,
  }: { title?: string; description?: string; actions?: Snippet; children: Snippet } = $props();
</script>

<section class="rounded-lg border border-border bg-bg-primary/40">
  {#if title || actions}
    <header class="flex items-start gap-3 border-b border-border px-4 py-2.5">
      <div class="min-w-0 flex-1">
        {#if title}<h3 class="text-xs font-semibold text-text-primary">{title}</h3>{/if}
        {#if description}<p class="mt-0.5 text-[11px] leading-snug text-text-muted">{description}</p>{/if}
      </div>
      {@render actions?.()}
    </header>
  {/if}
  <div class="divide-y divide-border">
    {@render children()}
  </div>
</section>
