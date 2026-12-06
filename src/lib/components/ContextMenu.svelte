<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    x,
    y,
    onclose,
    children,
  }: {
    x: number;
    y: number;
    onclose: () => void;
    children: Snippet;
  } = $props();

  function handleClickOutside() {
    onclose();
  }

  function handleContextMenu(e: MouseEvent) {
    e.preventDefault();
    onclose();
  }

  let menu = $state<HTMLDivElement | null>(null);
  /** Where it fits: moved left / up when it would leave the window. */
  let pos = $state<{ left: number; top: number } | null>(null);

  $effect(() => {
    if (!menu) return;
    const { width, height } = menu.getBoundingClientRect();
    const margin = 4;
    pos = {
      left: Math.max(margin, Math.min(x, window.innerWidth - width - margin)),
      top: Math.max(margin, y + height > window.innerHeight - margin ? y - height : y),
    };
  });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="fixed inset-0 z-50" onclick={handleClickOutside} oncontextmenu={handleContextMenu}>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div
    bind:this={menu}
    class="absolute z-50 min-w-[200px] max-h-[calc(100vh-8px)] overflow-y-auto rounded-lg border border-border bg-bg-secondary py-1 shadow-xl"
    style="left: {pos?.left ?? x}px; top: {pos?.top ?? y}px;"
    class:invisible={!pos}
    onclick={(e) => e.stopPropagation()}
  >
    {@render children()}
  </div>
</div>
