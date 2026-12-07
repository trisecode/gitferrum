<script lang="ts">
  import type { RefLabel } from "$lib/types";
  import { gitAction, renameBranch } from "$lib/services/git";
  import { refreshRepo, openCompare } from "$lib/services/repo-actions";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { GitBranch, Pencil, GitMerge, Trash2, GitPullRequestArrow } from "lucide-svelte";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import { startRefDrag, allowRefDrop, dropRef } from "$lib/services/branch-drop";
  import { fullRefName } from "$lib/utils/graph-filter";
  import { setGraphFilter } from "$lib/services/repo-actions";
  import { toggleHidden, toggleSolo } from "$lib/utils/graph-filter";
  import { Eye, EyeOff, Crosshair, FolderTree, GitCompareArrows, FlagTriangleRight } from "lucide-svelte";
  import { flowKindOf } from "$lib/utils/flow";
  import { openFlowFinish } from "$lib/services/flow";

  /** Branch → path of the other worktree it is checked out in. */
  let elsewhere = $derived(
    new Map(
      (repoStore.activeRepo?.worktrees ?? [])
        .filter((w) => !w.is_current && w.branch)
        .map((w) => [w.branch as string, w.path]),
    ),
  );

  /** Branch a drag is hovering, for the drop highlight. */
  let dropOver = $state<string | null>(null);
  let filter = $derived(repoStore.activeRepo?.graphFilter);
  function isHidden(b: RefLabel) {
    return !!filter?.hidden.includes(fullRefName(b));
  }
  function isSolo(b: RefLabel) {
    return !!filter?.solo.includes(fullRefName(b));
  }
  function toggleHide(b: RefLabel) {
    const repo = repoStore.activeRepo;
    if (repo) setGraphFilter(repo, toggleHidden(repo.graphFilter, fullRefName(b)));
  }
  function toggleSoloBranch(b: RefLabel) {
    const repo = repoStore.activeRepo;
    if (repo) setGraphFilter(repo, toggleSolo(repo.graphFilter, fullRefName(b)));
  }

  let { branches }: { branches: RefLabel[] } = $props();

  let menu = $state<{ x: number; y: number; branch: RefLabel } | null>(null);
  let showRenameInput = $state(false);
  let renameValue = $state("");

  function openMenu(e: MouseEvent, branch: RefLabel) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, branch };
    showRenameInput = false;
  }

  function closeMenu() {
    menu = null;
    showRenameInput = false;
  }

  async function handleCheckout(branch: string) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    try {
      await gitAction(repo.repoPath, "checkout", { branch });
      await refreshRepo();
    } catch (e) {
      repo.error = String(e);
    }
  }

  function handleDelete(force: boolean) {
    if (!menu) return;
    const branch = menu.branch;
    if (branch.is_head) {
      toastStore.error(i18n.t.cannotDeleteHead);
      closeMenu();
      return;
    }
    const name = branch.name;
    closeMenu();
    // Show confirmation dialog
    uiStore.deleteBranchConfirm = { name, force };
  }

  function handleStartRename() {
    if (!menu) return;
    renameValue = menu.branch.name;
    showRenameInput = true;
  }

  async function handleRename() {
    if (!menu || !renameValue.trim()) return;
    const oldName = menu.branch.name;
    const newName = renameValue.trim();
    if (oldName === newName) { closeMenu(); return; }
    closeMenu();
    const repo = repoStore.activeRepo;
    if (!repo) return;
    try {
      await renameBranch(repo.repoPath, oldName, newName);
      await refreshRepo();
      toastStore.success(i18n.t.branchRenamed(oldName, newName));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  function handleRebaseOnto() {
    if (!menu) return;
    const target = menu.branch.name;
    closeMenu();
    uiStore.rebaseOntoConfirm = { target };
  }

  /** What this branch has that the current one does not. */
  function handleCompare() {
    if (!menu) return;
    const name = menu.branch.name;
    const current = repoStore.currentBranch ?? "HEAD";
    closeMenu();
    openCompare(current, name, { from: current, to: name });
  }

  function handleMerge() {
    if (!menu) return;
    const name = menu.branch.name;
    closeMenu();
    uiStore.mergeDialogOpen = { preselectedBranch: name };
  }
</script>

{#each branches as branch}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    data-branch={branch.name}
    class="group/branch relative flex items-center"
    class:ref-drop-target={dropOver === branch.name}
    ondragover={(e) => { if (allowRefDrop(e)) dropOver = branch.name; }}
    ondragleave={() => dropOver === branch.name && (dropOver = null)}
    ondrop={(e) => { dropOver = null; dropRef(e, { name: branch.name, kind: "localbranch" }); }}
  >
  <button
    draggable="true"
    ondragstart={(e) => startRefDrag(e, { name: branch.name, kind: "localbranch" })}
    ondblclick={() => handleCheckout(branch.name)}
    oncontextmenu={(e) => openMenu(e, branch)}
    title={i18n.t.dragToMergeHint}
    class="flex min-w-0 flex-1 items-center gap-2 py-1 pl-4 pr-14 text-sm transition-colors hover:bg-bg-hover"
    class:opacity-40={isHidden(branch)}
    class:text-accent={branch.is_head}
    class:font-medium={branch.is_head}
    class:text-text-primary={!branch.is_head}
  >
    <GitBranch size={14} class={branch.is_head ? "text-accent" : "text-text-muted"} />
    <span class="truncate">{branch.name}</span>
    {#if elsewhere.has(branch.name)}
      <span data-in-worktree title={i18n.t.branchInWorktree(elsewhere.get(branch.name) ?? "")} class="shrink-0 text-text-muted">
        <FolderTree size={11} />
      </span>
    {/if}
    {#if branch.is_head}
      <span class="ml-auto text-[10px] text-accent">{i18n.t.head}</span>
    {/if}
  </button>
  <!-- Graph visibility: show/hide and solo -->
  <div class="absolute right-2 flex items-center gap-0.5 {isHidden(branch) || isSolo(branch) ? '' : 'invisible group-hover/branch:visible group-focus-within/branch:visible'}">
    <button
      onclick={() => toggleSoloBranch(branch)}
      class="rounded p-0.5 hover:bg-bg-tertiary {isSolo(branch) ? 'text-accent' : 'text-text-muted hover:text-text-primary'}"
      title={isSolo(branch) ? i18n.t.unsoloBranch : i18n.t.soloBranch}
      aria-label={isSolo(branch) ? i18n.t.unsoloBranch : i18n.t.soloBranch}
      aria-pressed={isSolo(branch)}
    ><Crosshair size={12} /></button>
    <button
      onclick={() => toggleHide(branch)}
      class="rounded p-0.5 text-text-muted hover:bg-bg-tertiary hover:text-text-primary"
      title={isHidden(branch) ? i18n.t.showInGraph : i18n.t.hideInGraph}
      aria-label={isHidden(branch) ? i18n.t.showInGraph : i18n.t.hideInGraph}
      aria-pressed={isHidden(branch)}
    >{#if isHidden(branch)}<EyeOff size={12} />{:else}<Eye size={12} />{/if}</button>
  </div>
  </div>
{:else}
  <p class="px-4 py-2 text-xs text-text-muted">{i18n.t.noBranches}</p>
{/each}

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} onclose={closeMenu}>
    {#if !showRenameInput}
      <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">{menu.branch.name}</div>
      <div class="my-1 border-t border-border"></div>
      {#if repoStore.activeRepo?.flow?.initialized && flowKindOf(repoStore.activeRepo.flow.config, menu.branch.name)}
        {@const branch = menu.branch.name}
        <ContextMenuItem label={i18n.t.flowFinish(branch)} icon={FlagTriangleRight} onclick={() => { const b = branch; closeMenu(); openFlowFinish(b); }} />
      {/if}
      <ContextMenuItem label={i18n.t.renameBranch} icon={Pencil} onclick={handleStartRename} />
      {#if !menu.branch.is_head}
        <ContextMenuItem label={i18n.t.mergeBranchInto} icon={GitMerge} onclick={handleMerge} />
        <ContextMenuItem label={i18n.t.rebaseOnto(menu.branch.name)} icon={GitPullRequestArrow} onclick={handleRebaseOnto} />
        <ContextMenuItem label={i18n.t.compareWith(repoStore.currentBranch ?? "HEAD")} icon={GitCompareArrows} onclick={handleCompare} />
        <div class="my-1 border-t border-border"></div>
        <ContextMenuItem label={i18n.t.deleteBranch} icon={Trash2} onclick={() => handleDelete(false)} danger />
        <ContextMenuItem label={i18n.t.forceDeleteBranch} icon={Trash2} onclick={() => handleDelete(true)} danger />
      {/if}
    {:else}
      <div class="px-3 py-2">
        <label for="rename-branch" class="block text-xs text-text-secondary mb-1">{i18n.t.newBranchNameLabel}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          id="rename-branch"
          bind:value={renameValue}
          onkeydown={(e) => e.key === "Enter" && handleRename()}
          class="w-full rounded border border-border bg-bg-primary px-2 py-1 text-sm text-text-primary focus:border-accent focus:outline-none"
          autofocus
        />
        <div class="mt-2 flex justify-end gap-1">
          <button onclick={closeMenu} class="rounded px-2 py-1 text-xs text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
          <button
            onclick={handleRename}
            disabled={!renameValue.trim()}
            class="rounded bg-accent px-2 py-1 text-xs font-medium text-white hover:bg-accent-hover disabled:opacity-50"
          >{i18n.t.confirm}</button>
        </div>
      </div>
    {/if}
  </ContextMenu>
{/if}
