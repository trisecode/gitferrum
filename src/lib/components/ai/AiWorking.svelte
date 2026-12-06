<script lang="ts">
  import { onDestroy } from "svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { Sparkles, Square } from "lucide-svelte";

  /**
   * What a running assistant request looks like everywhere: a twinkling
   * sparkle, what it is doing, the seconds so far (slow CLIs answer only at
   * the end) and a stop button.
   */
  let {
    label,
    onstop,
    stopAttr,
    size = "sm",
  }: {
    label: string;
    onstop?: () => void;
    /** A data attribute for the stop button (tests find it by that). */
    stopAttr?: string;
    size?: "xs" | "sm";
  } = $props();

  const started = Date.now();
  let seconds = $state(0);
  const timer = setInterval(() => (seconds = Math.floor((Date.now() - started) / 1000)), 1000);
  onDestroy(() => clearInterval(timer));

  let icon = $derived(size === "xs" ? 10 : 12);
</script>

<span
  data-ai-working
  role="status"
  aria-live="polite"
  class="inline-flex shrink-0 items-center gap-1 rounded-full bg-accent/10 font-medium text-accent {size === 'xs'
    ? 'px-1.5 py-px text-[10px]'
    : 'px-2 py-0.5 text-[11px]'}"
>
  <Sparkles size={icon} class="ai-sparkle" />
  <span>{label}</span>
  {#if seconds >= 2}<span class="tabular-nums text-accent/70">{seconds} s</span>{/if}
  {#if onstop}
    <button
      type="button"
      onclick={onstop}
      {...stopAttr ? { [stopAttr]: "" } : {}}
      title={i18n.t.aiStop}
      aria-label={i18n.t.aiStop}
      class="-mr-0.5 ml-0.5 rounded-full p-0.5 hover:bg-accent/20"
    ><Square size={icon - 2} /></button>
  {/if}
</span>
