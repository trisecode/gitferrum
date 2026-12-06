<script lang="ts">
  import type { StashEntry } from "$lib/types";
  import { openStash, runStashAction, confirmDropStash } from "$lib/services/repo-actions";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { relativeTime } from "$lib/utils/time";
  import { Archive, Play, Trash2, ArrowDownToLine, GitBranchPlus, Eye } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";

  let stashes = $derived(repoStore.activeRepo?.stashes ?? []);
  let shown = $derived(repoStore.activeRepo?.stashView?.stash.oid ?? null);
  let menu = $state<{ x: number; y: number; stash: StashEntry } | null>(null);

  function openMenu(e: MouseEvent, stash: StashEntry) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, stash };
  }

  function act(fn: (s: StashEntry) => unknown) {
    const s = menu?.stash;
    menu = null;
    if (s) fn(s);
  }
</script>

{#if stashes.length > 0}
  {#each stashes as stash (stash.oid)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      data-stash={stash.index}
      oncontextmenu={(e) => openMenu(e, stash)}
      class="group flex w-full items-center gap-2 px-4 py-1 text-sm text-text-primary transition-colors hover:bg-bg-hover"
      class:bg-bg-hover={shown === stash.oid}
    >
      <button
        onclick={() => openStash(stash)}
        title={`stash@{${stash.index}}${stash.branch ? ` · ${i18n.t.stashMadeOn(stash.branch)}` : ""} · ${relativeTime(stash.timestamp, i18n.t)}`}
        class="flex min-w-0 flex-1 items-center gap-2 text-left"
      >
        <Archive size={14} class="shrink-0 text-text-muted" />
        <span class="flex-1 truncate">{stash.message}</span>
      </button>
      <span class="hidden shrink-0 items-center gap-0.5 group-hover:flex">
        <button data-stash-apply onclick={() => runStashAction("apply", stash)} class="rounded p-0.5 text-text-muted hover:text-diff-add" title={i18n.t.applyStash}>
          <Play size={12} />
        </button>
        <button data-stash-pop onclick={() => runStashAction("pop", stash)} class="rounded p-0.5 text-text-muted hover:text-diff-add" title={i18n.t.popStash}>
          <ArrowDownToLine size={12} />
        </button>
        <button data-stash-drop onclick={() => confirmDropStash(stash)} class="rounded p-0.5 text-text-muted hover:text-diff-remove" title={i18n.t.dropStash}>
          <Trash2 size={12} />
        </button>
      </span>
    </div>
  {/each}
{:else}
  <p class="px-4 py-2 text-xs text-text-muted">{i18n.t.noStashes}</p>
{/if}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">stash@&lbrace;{menu.stash.index}&rbrace;</div>
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.showStash} icon={Eye} onclick={() => act(openStash)} />
    <ContextMenuItem label={i18n.t.applyStash} icon={Play} onclick={() => act((s) => runStashAction("apply", s))} />
    <ContextMenuItem label={i18n.t.popStash} icon={ArrowDownToLine} onclick={() => act((s) => runStashAction("pop", s))} />
    <ContextMenuItem label={i18n.t.stashToBranch} icon={GitBranchPlus} onclick={() => act((s) => (uiStore.stashBranchFor = s))} />
    <div class="my-1 border-t border-border"></div>
    <ContextMenuItem label={i18n.t.dropStash} icon={Trash2} onclick={() => act(confirmDropStash)} danger />
  </ContextMenu>
{/if}
