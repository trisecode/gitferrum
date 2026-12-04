<script lang="ts">
  import type { CiStatus } from "$lib/types";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { ciColor } from "$lib/utils/forge";
  import { CircleCheck, CircleX, CircleDot, CircleMinus } from "lucide-svelte";

  let { status, size = 11 }: { status: CiStatus | null | undefined; size?: number } = $props();

  let label = $derived(
    !status
      ? ""
      : status.state === "success"
        ? i18n.t.ciSuccess
        : status.state === "failure"
          ? i18n.t.ciFailure
          : status.state === "pending"
            ? i18n.t.ciPending
            : i18n.t.ciNeutral,
  );
  let passed = $derived(status?.checks.filter((c) => c.state === "success").length ?? 0);
  let title = $derived(
    status ? `${label} · ${i18n.t.ciSummary(passed, status.checks.length)}\n${status.checks.map((c) => `${c.state === "success" ? "✓" : c.state === "failure" ? "✗" : "•"} ${c.name}`).join("\n")}` : "",
  );
</script>

{#if status && status.state !== "none"}
  <span data-ci={status.state} {title} aria-label={label} class="inline-flex shrink-0 {ciColor(status.state)}">
    {#if status.state === "success"}
      <CircleCheck {size} />
    {:else if status.state === "failure"}
      <CircleX {size} />
    {:else if status.state === "pending"}
      <CircleDot {size} class="animate-pulse" />
    {:else}
      <CircleMinus {size} />
    {/if}
  </span>
{/if}
