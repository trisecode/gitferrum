<script lang="ts">
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { dropLabel, runDrop, type DropAction, type DropOption } from "$lib/services/branch-drop";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import MergeForecast from "./MergeForecast.svelte";
  import { GitMerge, GitPullRequestArrow, FastForward, ArrowUpFromLine } from "lucide-svelte";

  const icons: Record<DropAction, typeof GitMerge> = {
    merge: GitMerge,
    rebase: GitPullRequestArrow,
    "fast-forward": FastForward,
    push: ArrowUpFromLine,
  };

  function close() {
    uiStore.branchDrop = null;
  }

  function choose(o: DropOption) {
    close();
    runDrop(o);
  }
</script>

{#if uiStore.branchDrop}
  {@const drop = uiStore.branchDrop}
  <ContextMenu x={drop.x} y={drop.y} onclose={close}>
    <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">
      {i18n.t.dropMenuTitle(drop.source.name, drop.target.name)}
    </div>
    {#if drop.options.some((o) => o.action === "merge" || o.action === "rebase")}
      <!-- The same files conflict either way (a rebase may stop on each commit). -->
      <MergeForecast ours={drop.target.name} theirs={drop.source.name} compact />
    {/if}
    <div class="my-1 border-t border-border"></div>
    {#each drop.options as option}
      <ContextMenuItem label={dropLabel(option)} icon={icons[option.action]} onclick={() => choose(option)} />
    {/each}
  </ContextMenu>
{/if}
