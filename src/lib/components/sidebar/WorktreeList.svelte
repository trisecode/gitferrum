<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { openWorktree, confirmRemoveWorktree, toggleWorktreeLock, pruneMissingWorktrees } from "$lib/services/repo-tools";
  import type { Worktree } from "$lib/types";
  import { FolderTree, ExternalLink, Trash2, Lock, LockOpen, Eraser } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";

  let worktrees = $derived(repoStore.activeRepo?.worktrees ?? []);
  let menu = $state<{ x: number; y: number; wt: Worktree } | null>(null);

  const folder = (p: string) => p.split("/").filter(Boolean).pop() ?? p;

  /** Runs before closing: the menu's item is read from `menu`. */
  function run(fn: () => unknown) {
    fn();
    menu = null;
  }
</script>

{#each worktrees as wt (wt.path)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    data-worktree={wt.path}
    oncontextmenu={(e) => { e.preventDefault(); menu = { x: e.clientX, y: e.clientY, wt }; }}
    ondblclick={() => !wt.is_current && !wt.prunable && openWorktree(wt)}
    title={wt.path}
    class="group/wt flex w-full items-center gap-2 px-4 py-1 text-sm text-text-primary transition-colors hover:bg-bg-hover"
    class:opacity-50={wt.prunable}
  >
    <FolderTree size={14} class="shrink-0 {wt.is_current ? 'text-accent' : 'text-text-muted'}" />
    <span class="min-w-0 flex-1 truncate">
      {wt.branch ?? wt.head?.slice(0, 7) ?? folder(wt.path)}
      <span class="text-[10px] text-text-muted">
        {folder(wt.path)}
        {#if wt.is_current} · {i18n.t.worktreeHere}{/if}
        {#if wt.is_main} · {i18n.t.worktreeMain}{/if}
        {#if !wt.branch && !wt.bare} · {i18n.t.worktreeDetached}{/if}
        {#if wt.prunable} · {i18n.t.worktreeMissing}{/if}
      </span>
    </span>
    {#if wt.locked}<Lock size={11} class="shrink-0 text-text-muted" aria-label={i18n.t.worktreeLocked} />{/if}
    {#if !wt.is_current && !wt.prunable}
      <button
        onclick={() => openWorktree(wt)}
        title={i18n.t.openWorktree}
        aria-label={i18n.t.openWorktree}
        class="hidden shrink-0 rounded p-0.5 text-text-muted hover:text-accent group-hover/wt:block"
      >
        <ExternalLink size={12} />
      </button>
    {/if}
  </div>
{/each}

{#if menu}
  {@const wt = menu.wt}
  <ContextMenu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    <div class="max-w-[260px] truncate px-3 py-1 text-[10px] font-semibold tracking-wider text-text-muted">{wt.path}</div>
    <div class="my-1 border-t border-border"></div>
    {#if !wt.is_current && !wt.prunable}
      <ContextMenuItem label={i18n.t.openWorktree} icon={ExternalLink} onclick={() => run(() => openWorktree(wt))} />
    {/if}
    {#if !wt.is_main}
      <ContextMenuItem
        label={wt.locked ? i18n.t.unlockWorktree : i18n.t.lockWorktree}
        icon={wt.locked ? LockOpen : Lock}
        onclick={() => run(() => toggleWorktreeLock(wt))}
      />
    {/if}
    {#if wt.prunable}
      <ContextMenuItem label={i18n.t.pruneWorktrees} icon={Eraser} onclick={() => run(pruneMissingWorktrees)} />
    {:else if !wt.is_main && !wt.is_current}
      <ContextMenuItem label={i18n.t.removeWorktree} icon={Trash2} onclick={() => run(() => confirmRemoveWorktree(wt))} danger />
    {/if}
  </ContextMenu>
{/if}
