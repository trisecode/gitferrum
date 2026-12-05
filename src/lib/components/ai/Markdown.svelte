<script lang="ts">
  import { parseMarkdown, type Inline } from "$lib/utils/markdown-lite";

  let { text }: { text: string } = $props();
  let blocks = $derived(parseMarkdown(text));
</script>

{#snippet inlines(parts: Inline[])}
  {#each parts as p}
    {#if p.code}<code class="rounded bg-bg-tertiary px-1 font-mono text-[11px]">{p.text}</code>
    {:else if p.bold}<strong class="font-semibold text-text-primary">{p.text}</strong>
    {:else if p.italic}<em>{p.text}</em>
    {:else}{p.text}{/if}
  {/each}
{/snippet}

<div class="space-y-2 text-xs leading-relaxed text-text-secondary">
  {#each blocks as b}
    {#if b.kind === "heading"}
      <p class="font-semibold text-text-primary">{@render inlines(b.inlines)}</p>
    {:else if b.kind === "paragraph"}
      <p>{@render inlines(b.inlines)}</p>
    {:else if b.kind === "list"}
      <svelte:element this={b.ordered ? "ol" : "ul"} class="ml-4 space-y-0.5 {b.ordered ? 'list-decimal' : 'list-disc'}">
        {#each b.items as item}
          <li>{@render inlines(item)}</li>
        {/each}
      </svelte:element>
    {:else}
      <pre class="overflow-x-auto rounded bg-bg-primary p-2 font-mono text-[11px] text-text-primary">{b.text}</pre>
    {/if}
  {/each}
</div>
