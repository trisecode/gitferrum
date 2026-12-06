<script lang="ts">
  import { shortcutsStore } from "$lib/stores/shortcuts.svelte";
  import type { ShortcutId } from "$lib/utils/keymap";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { getDiff, getCommitGraph, cherryPick, revertCommit, resetToCommit, searchCommits } from "$lib/services/git";
  import { tick } from "svelte";
  import { refreshRepo, fetchAction, pullAction, pushAction, undoAction, redoAction, describeUndo, openCompare } from "$lib/services/repo-actions";
  import { networkStore } from "$lib/stores/network.svelte";
  import NetworkActivity from "../NetworkActivity.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import CommitRow from "./CommitRow.svelte";
  import GraphLanes from "./GraphLanes.svelte";
  import LoadingState from "../LoadingState.svelte";
  import OperationBanner from "../OperationBanner.svelte";
  import BisectBanner from "../BisectBanner.svelte";
  import { markBisect, startBisect, bisectMarkOf } from "$lib/services/repo-tools";
  import ContextMenu from "../ContextMenu.svelte";
  import ContextMenuItem from "../ContextMenuItem.svelte";
  import type { CommitNode } from "$lib/types";
  import { ROW_HEIGHT, graphWidth, visibleRange } from "$lib/utils/graph-layout";
  import { ArrowDownToLine, ArrowUpFromLine, RefreshCw, Tag, Cherry, Undo2, RotateCcw, Copy, GitMerge, Search, ChevronUp, ChevronDown, X, ListOrdered, Undo, Redo, GitBranchPlus } from "lucide-svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toggleSelected, rangeSelect, selectedNodes, pickOrder, revertOrder, squashPlan } from "$lib/utils/selection";
  import { isFiltered } from "$lib/utils/graph-filter";
  import GraphFilterBar from "./GraphFilterBar.svelte";
  import { Filter, Layers, History, Crosshair, ThumbsUp, ThumbsDown, FolderTree, GitCompareArrows, FileCode, FileDown } from "lucide-svelte";
  import { copyPatch, savePatch, patchName } from "$lib/services/patches";
  import { applyFixupsAction } from "$lib/services/fixup";
  import { Wrench } from "lucide-svelte";

  /** Rows requested per page when scrolling past the loaded history. */
  const PAGE_SIZE = 500;

  let scrollContainer: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let viewportHeight = $state(0);
  let isLoadingMore = $state(false);
  /** The network command running for this repository, if any. */
  let netOp = $derived(networkStore.forRepo(repoStore.activeRepo?.repoPath));
  let actionInProgress = $derived(netOp?.kind ?? null);
  let commitMenu = $state<{ x: number; y: number; commit: CommitNode } | null>(null);

  let behind = $derived(repoStore.status?.behind ?? 0);
  let ahead = $derived(repoStore.status?.ahead ?? 0);

  function openCommitMenu(e: MouseEvent, commit: CommitNode) {
    e.preventDefault();
    // Right-click outside the selection starts over with that commit.
    const repo = repoStore.activeRepo;
    if (repo && repo.multiSelect.length > 0 && !repo.multiSelect.includes(commit.oid)) repo.multiSelect = [];
    commitMenu = { x: e.clientX, y: e.clientY, commit };
  }

  // ─── Multi-selection ───

  let multiSet = $derived(new Set(repoStore.activeRepo?.multiSelect ?? []));
  let picked = $derived(selectedNodes(repoStore.commitGraph?.nodes ?? [], repoStore.activeRepo?.multiSelect ?? []));
  let squash = $derived(squashPlan(picked));
  let batchMenu = $derived(!!commitMenu && picked.length > 1 && multiSet.has(commitMenu.commit.oid));

  function clearSelection() {
    const repo = repoStore.activeRepo;
    if (repo) repo.multiSelect = [];
  }

  async function runBatch(run: (path: string) => Promise<import("$lib/types").PullResult>, success: string) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    closeCommitMenu();
    try {
      const result = await run(repo.repoPath);
      repo.multiSelect = [];
      await refreshRepo();
      if (result.has_conflicts) {
        uiStore.mergeConflict = { files: result.conflict_files, repoPath: repo.repoPath };
      } else {
        toastStore.success(success);
      }
    } catch (e) {
      toastStore.error(String(e));
      await refreshRepo();
    }
  }

  function batchCherryPick() {
    const oids = pickOrder(picked);
    return runBatch((path) => cherryPick(path, oids), i18n.t.cherryPickedN(oids.length));
  }

  function batchRevert() {
    const oids = revertOrder(picked);
    return runBatch((path) => revertCommit(path, oids), i18n.t.revertedN(oids.length));
  }

  /** Two commits picked: what changed from the older to the newer. */
  function compareTwo() {
    if (picked.length !== 2) return;
    const [newer, older] = picked;
    closeCommitMenu();
    openCompare(older.oid, newer.oid, { from: older.short_oid, to: newer.short_oid }, false);
  }

  function compareWithHead() {
    const c = commitMenu?.commit;
    closeCommitMenu();
    if (c) openCompare(c.oid, "HEAD", { from: c.short_oid, to: repoStore.currentBranch ?? "HEAD" }, false);
  }

  function batchSquash() {
    if (!squash) return;
    closeCommitMenu();
    uiStore.rebaseDialog = squash;
    clearSelection();
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape" || picked.length === 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("input, textarea, select, [role=dialog]")) return;
    clearSelection();
  }

  /** Close the commit menu, then run `fn` (which may read the menu's commit first). */
  function commitAction(fn: () => unknown) {
    fn();
    closeCommitMenu();
  }

  function closeCommitMenu() {
    commitMenu = null;
  }

  async function handleCherryPick() {
    if (!commitMenu) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    const oid = commitMenu.commit.oid;
    closeCommitMenu();
    try {
      const result = await cherryPick(repo.repoPath, [oid]);
      await refreshRepo();
      if (result.has_conflicts) {
        uiStore.mergeConflict = { files: result.conflict_files, repoPath: repo.repoPath };
      } else {
        toastStore.success(i18n.t.cherryPickApplied);
      }
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleRevert() {
    if (!commitMenu) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    const oid = commitMenu.commit.oid;
    closeCommitMenu();
    try {
      const result = await revertCommit(repo.repoPath, [oid]);
      await refreshRepo();
      if (result.has_conflicts) {
        uiStore.mergeConflict = { files: result.conflict_files, repoPath: repo.repoPath };
      } else {
        toastStore.success(i18n.t.commitReverted);
      }
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleReset(mode: string) {
    if (!commitMenu) return;
    const commit = commitMenu.commit;
    if (mode === "hard") {
      uiStore.resetConfirm = { commit: commit.oid, shortOid: commit.short_oid, mode };
      closeCommitMenu();
      return;
    }
    const repo = repoStore.activeRepo;
    if (!repo) return;
    closeCommitMenu();
    try {
      await resetToCommit(repo.repoPath, commit.oid, mode);
      await refreshRepo();
      toastStore.success(i18n.t.resetComplete(mode));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  function handleInteractiveRebase() {
    if (!commitMenu) return;
    uiStore.rebaseDialog = { base: commitMenu.commit.oid, shortBase: commitMenu.commit.short_oid };
    closeCommitMenu();
  }

  function handleFixup() {
    if (!commitMenu) return;
    const c = commitMenu.commit;
    uiStore.fixupDialog = { oid: c.oid, shortOid: c.short_oid, subject: c.message };
    closeCommitMenu();
  }

  let applyingFixups = $state(false);
  async function applyPendingFixups() {
    if (applyingFixups) return;
    applyingFixups = true;
    await applyFixupsAction();
    applyingFixups = false;
  }

  function handleCreateBranch() {
    if (!commitMenu) return;
    uiStore.createBranch = { startPoint: commitMenu.commit.oid, label: commitMenu.commit.short_oid };
    closeCommitMenu();
  }

  function handleCreateTag() {
    if (!commitMenu) return;
    uiStore.createTag = { commit: commitMenu.commit.oid, shortOid: commitMenu.commit.short_oid };
    closeCommitMenu();
  }

  /** The selected commits, or the one right-clicked, oldest first. */
  function patchOids(): string[] {
    return batchMenu ? pickOrder(picked) : commitMenu ? [commitMenu.commit.oid] : [];
  }

  function handleCopyPatch() {
    const oids = patchOids();
    closeCommitMenu();
    copyPatch(oids);
  }

  function handleSavePatch() {
    const oids = patchOids();
    const name = oids.length === 1 ? patchName(commitMenu?.commit.message ?? "") : `${oids.length}-commits`;
    closeCommitMenu();
    savePatch(oids, name);
  }

  async function handleCopySha() {
    if (!commitMenu) return;
    await navigator.clipboard.writeText(commitMenu.commit.oid);
    toastStore.success(i18n.t.shaCopied);
    closeCommitMenu();
  }

  const handleFetch = () => fetchAction();
  const handlePull = () => pullAction();
  const handlePush = () => pushAction();

  let nodes = $derived(repoStore.commitGraph?.nodes ?? []);
  let graphFiltered = $derived(!!repoStore.activeRepo && isFiltered(repoStore.activeRepo.graphFilter));
  let edges = $derived(repoStore.commitGraph?.edges ?? []);
  let width = $derived(graphWidth(repoStore.commitGraph?.max_column ?? 0));
  let range = $derived(visibleRange(scrollTop, viewportHeight, nodes.length));
  let visibleRows = $derived(nodes.slice(range.first, range.last + 1));
  let headOid = $derived(
    nodes.find((n) => n.refs.some((r) => r.is_head))?.oid ?? null,
  );

  // Switching repos must not keep the previous repo's scroll offset.
  $effect(() => {
    repoStore.activeRepoId;
    if (scrollContainer) scrollContainer.scrollTop = 0;
    scrollTop = 0;
  });

  /** Where a Shift-click range starts. */
  let selectionAnchor: string | null = null;

  async function handleSelectCommit(commit: CommitNode, e?: MouseEvent) {
    const repo = repoStore.activeRepo;
    if (!repo) return;

    if (e && (e.metaKey || e.ctrlKey)) {
      let list = repo.multiSelect;
      // Start from the commit already open in the detail pane.
      if (list.length === 0 && repo.selectedCommit && repo.selectedCommit.oid !== commit.oid) {
        list = [repo.selectedCommit.oid];
      }
      repo.multiSelect = toggleSelected(list, commit.oid);
      selectionAnchor = commit.oid;
      return;
    }
    if (e?.shiftKey) {
      const anchor = selectionAnchor ?? repo.selectedCommit?.oid ?? commit.oid;
      repo.multiSelect = rangeSelect(nodes, anchor, commit.oid);
      return;
    }
    repo.multiSelect = [];
    selectionAnchor = commit.oid;

    if (repoStore.selectedCommit?.oid === commit.oid) {
      repo.selectedCommit = null;
      repo.diff = null;
      // With a comparison open, it shows again instead.
      if (!repo.compare) uiStore.detailPaneOpen = false;
      return;
    }
    await selectCommit(commit);
  }

  async function selectCommit(commit: CommitNode) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    repo.selectedCommit = commit;
    repo.stashView = null;
    repo.diffContext = null;
    repo.conflictPath = null;
    repo.fileView = null;
    repo.prView = null;
    uiStore.openDetailPane();

    try {
      const diff = await getDiff(repo.repoPath, commit.oid, undefined, uiStore.ignoreWhitespace);
      repo.diff = diff;
    } catch (e) {
      repo.error = String(e);
    }
  }

  async function handleScroll() {
    if (!scrollContainer) return;
    scrollTop = scrollContainer.scrollTop;
    if (isLoadingMore) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;

    const { scrollHeight, clientHeight } = scrollContainer;
    // Prefetch well before the end so fast scrolling rarely hits a blank area.
    const nearBottom = scrollHeight - scrollTop - clientHeight < ROW_HEIGHT * 100;

    if (nearBottom) await loadMore(PAGE_SIZE);
  }

  /** Append up to `count` rows to the loaded graph. */
  async function loadMore(count: number) {
    const repo = repoStore.activeRepo;
    if (!repo?.commitGraph || isLoadingMore) return;
    const loaded = repo.commitGraph.nodes.length;
    if (loaded >= repo.commitGraph.total_count) return;
    isLoadingMore = true;
    try {
      const more = await getCommitGraph(repo.repoPath, loaded, count, repo.graphFilter);
      // Ignore the page if the graph was replaced (refresh) meanwhile, or
      // comes from another layout (a ref moved): rows would not line up.
      if (
        repo.commitGraph &&
        repo.commitGraph.nodes.length === loaded &&
        repo.commitGraph.version === more.version &&
        more.nodes.length > 0
      ) {
        repo.commitGraph = {
          version: more.version,
          nodes: repo.commitGraph.nodes.concat(more.nodes),
          edges: repo.commitGraph.edges.concat(more.edges),
          total_count: more.total_count,
          max_column: more.max_column,
        };
      }
    } finally {
      isLoadingMore = false;
    }
  }

  // ─── Search ───

  let searchInput: HTMLInputElement | undefined = $state();
  let query = $state("");
  let matches = $state<number[]>([]);
  let matchIdx = $state(-1);
  let searching = $state(false);
  let lastQuery = "";
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let matchSet = $derived(new Set(matches));

  $effect(() => {
    uiStore.searchFocusRequest;
    if (uiStore.searchOpen) tick().then(() => searchInput?.select());
  });

  // A code search's text is highlighted in the diffs it leads to.
  $effect(() => {
    const q = query.trim();
    uiStore.codeSearch = uiStore.searchOpen && q.startsWith("code:") ? q.slice(5).trim() || null : null;
  });

  // Re-run (debounced) when the query changes, and when the graph is
  // refreshed, since new commits shift the rows.
  $effect(() => {
    const q = query.trim();
    const repo = repoStore.activeRepo;
    repoStore.commitGraph;
    clearTimeout(searchTimer);
    if (!uiStore.searchOpen || !q || !repo) {
      matches = [];
      matchIdx = -1;
      searching = false;
      lastQuery = "";
      return;
    }
    searching = true;
    searchTimer = setTimeout(() => runSearch(repo.repoPath, q), 250);
  });

  async function runSearch(path: string, q: string) {
    try {
      const rows = await searchCommits(path, q, repoStore.activeRepo?.graphFilter);
      if (query.trim() !== q || repoStore.activeRepo?.repoPath !== path) return;
      const isNewQuery = q !== lastQuery;
      const previousRow = matches[matchIdx];
      matches = rows;
      lastQuery = q;
      if (isNewQuery) {
        matchIdx = rows.length ? 0 : -1;
        if (rows.length) await goToMatch(0);
      } else {
        matchIdx = previousRow === undefined ? -1 : rows.indexOf(previousRow);
      }
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      searching = false;
    }
  }

  async function goToMatch(i: number) {
    if (!matches.length) return;
    matchIdx = (i + matches.length) % matches.length;
    const row = matches[matchIdx];

    const loaded = repoStore.commitGraph?.nodes.length ?? 0;
    if (row >= loaded) await loadMore(row - loaded + PAGE_SIZE);

    const commit = repoStore.commitGraph?.nodes[row];
    if (!commit || !scrollContainer) return;
    scrollContainer.scrollTop = Math.max(0, row * ROW_HEIGHT - viewportHeight / 2 + ROW_HEIGHT / 2);
    scrollTop = scrollContainer.scrollTop;
    await selectCommit(commit);
  }

  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      goToMatch(matchIdx + (e.shiftKey ? -1 : 1));
    } else if (e.key === "Escape") {
      e.stopPropagation();
      closeSearch();
    }
  }

  function closeSearch() {
    uiStore.searchOpen = false;
    query = "";
  }

  // ─── Reveal a commit asked for elsewhere (blame, file history) ───

  $effect(() => {
    const req = uiStore.revealRequest;
    const repo = repoStore.activeRepo;
    if (!req || !repo) return;
    searchCommits(repo.repoPath, req.oid, repo.graphFilter)
      .then(async (rows) => {
        if (uiStore.revealRequest !== req || !rows.length) return;
        const row = rows[0];
        const loaded = repoStore.commitGraph?.nodes.length ?? 0;
        if (row >= loaded) await loadMore(row - loaded + PAGE_SIZE);
        const commit = repoStore.commitGraph?.nodes[row];
        if (!commit || !scrollContainer) return;
        scrollContainer.scrollTop = Math.max(0, row * ROW_HEIGHT - viewportHeight / 2 + ROW_HEIGHT / 2);
        scrollTop = scrollContainer.scrollTop;
        await selectCommit(commit);
      })
      .catch((e) => toastStore.error(String(e)));
  });
  /** A tooltip with the action's shortcut, when it has one. */
  function withKey(text: string, id: ShortcutId): string {
    const k = shortcutsStore.label(id);
    return k ? `${text} (${k})` : text;
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<main class="@container relative flex min-h-0 flex-1 flex-col overflow-hidden bg-bg-primary">
  <div class="flex items-center justify-between gap-2 border-b border-border px-3 py-1.5">
    <span class="min-w-0 truncate text-xs font-semibold uppercase tracking-wider text-text-muted">
      {i18n.t.commits}
      {#if repoStore.commitGraph}
        <span class="font-normal">({repoStore.commitGraph.total_count})</span>
      {/if}
    </span>

    <div class="flex items-center gap-1">
      <button
        onclick={() => (uiStore.searchOpen ? closeSearch() : uiStore.openSearch())}
        class="flex items-center rounded px-1.5 py-0.5 text-xs transition-colors hover:bg-bg-hover hover:text-text-primary"
        class:text-accent={uiStore.searchOpen}
        class:text-text-secondary={!uiStore.searchOpen}
        title={withKey(i18n.t.searchCommits, "search")}
      >
        <Search size={13} />
      </button>
      <button
        onclick={() => (uiStore.filterBarOpen = !uiStore.filterBarOpen)}
        class="relative flex items-center rounded px-1.5 py-0.5 text-xs transition-colors hover:bg-bg-hover hover:text-text-primary"
        class:text-accent={uiStore.filterBarOpen || graphFiltered}
        class:text-text-secondary={!uiStore.filterBarOpen && !graphFiltered}
        title={i18n.t.filterGraph}
        aria-label={i18n.t.filterGraph}
        aria-pressed={uiStore.filterBarOpen}
      >
        <Filter size={13} />
        {#if graphFiltered}
          <span class="absolute right-0.5 top-0.5 h-1.5 w-1.5 rounded-full bg-accent"></span>
        {/if}
      </button>
      <button
        onclick={() => (uiStore.reflogOpen = true)}
        class="flex items-center rounded px-1.5 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
        title={i18n.t.reflog}
        aria-label={i18n.t.reflog}
      >
        <History size={13} />
      </button>
      <button
        onclick={() => undoAction()}
        disabled={!repoStore.activeRepo?.undo || !!actionInProgress}
        class="flex items-center rounded px-1.5 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-30"
        title={repoStore.activeRepo?.undo ? withKey(i18n.t.undoTooltip(describeUndo(repoStore.activeRepo.undo)), "undo") : i18n.t.nothingToUndo}
      >
        <Undo size={13} />
      </button>
      {#if repoStore.activeRepo?.redo}
        <button
          onclick={() => redoAction()}
          disabled={!!actionInProgress}
          class="flex items-center rounded px-1.5 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-30"
          title={withKey(i18n.t.redoTooltip(describeUndo(repoStore.activeRepo.redo)), "redo")}
        >
          <Redo size={13} />
        </button>
      {/if}
      <div class="mx-0.5 h-4 w-px bg-border"></div>
      <button onclick={() => (uiStore.createBranch = { startPoint: "", label: "HEAD" })} class="flex items-center gap-1 rounded px-2 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary" title={i18n.t.newBranchTooltip}>
        <GitBranchPlus size={13} />
        <span class="hidden @[30rem]:inline">{i18n.t.newBranchAction}</span>
      </button>
      <button onclick={() => (uiStore.mergeDialogOpen = {})} class="flex items-center gap-1 rounded px-2 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary" title={i18n.t.mergeBranches}>
        <GitMerge size={13} />
        <span class="hidden @[30rem]:inline">{i18n.t.mergeAction}</span>
      </button>
      <div class="mx-0.5 h-4 w-px bg-border"></div>
      <button onclick={handleFetch} disabled={!!actionInProgress} class="relative flex items-center gap-1 rounded px-2 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-40" title={i18n.t.fetchTooltip}>
        <RefreshCw size={13} class={actionInProgress === "fetch" ? "animate-spin" : ""} />
        <span class="hidden @[36rem]:inline">{i18n.t.fetch}</span>
      </button>
      <button onclick={handlePull} disabled={!!actionInProgress} class="relative flex items-center gap-1 rounded px-2 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-40" title={i18n.t.pullTooltip(behind)}>
        <ArrowDownToLine size={13} class={actionInProgress === "pull" ? "animate-pulse" : ""} />
        <span class="hidden @[36rem]:inline">{i18n.t.pull}</span>
        {#if behind > 0}
          <span class="absolute -right-0.5 -top-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-diff-remove px-1 text-[9px] font-bold text-white">{behind}</span>
        {/if}
      </button>
      <button onclick={handlePush} disabled={!!actionInProgress} class="relative flex items-center gap-1 rounded px-2 py-0.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-40" title={i18n.t.pushTooltip(ahead)}>
        <ArrowUpFromLine size={13} class={actionInProgress === "push" ? "animate-pulse" : ""} />
        <span class="hidden @[36rem]:inline">{i18n.t.push}</span>
        {#if ahead > 0}
          <span class="absolute -right-0.5 -top-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[9px] font-bold text-white">{ahead}</span>
        {/if}
      </button>
    </div>
  </div>

  <NetworkActivity />
  <OperationBanner />
  <BisectBanner />
  {#if repoStore.activeRepo && repoStore.activeRepo.fixups.length > 0 && repoStore.activeRepo.operation === "normal"}
    {@const fixups = repoStore.activeRepo.fixups}
    <div data-fixups-banner class="flex items-center gap-2 border-b border-accent/30 bg-accent/10 px-3 py-1.5 text-xs">
      <Wrench size={14} class="shrink-0 text-accent" />
      <span class="min-w-0 flex-1 truncate text-text-primary" title={fixups.map((f) => `${f.target.slice(0, 7)} ${f.target_subject}`).join("\n")}>
        {i18n.t.fixupsPending(fixups.length)}
      </span>
      <button
        onclick={applyPendingFixups}
        disabled={applyingFixups}
        data-fixups-apply
        class="shrink-0 rounded bg-accent px-2 py-0.5 font-medium text-white hover:opacity-90 disabled:opacity-40"
      >
        {i18n.t.fixupsApply}
      </button>
    </div>
  {/if}

  {#if uiStore.searchOpen}
    <div class="flex items-center gap-2 border-b border-border bg-bg-secondary px-3 py-1">
      <Search size={13} class="shrink-0 text-text-muted" />
      <input
        bind:this={searchInput}
        bind:value={query}
        onkeydown={onSearchKeydown}
        placeholder={i18n.t.searchPlaceholder}
        title={i18n.t.searchHelp}
        aria-label={i18n.t.searchCommits}
        spellcheck="false"
        class="min-w-0 flex-1 bg-transparent py-0.5 text-xs text-text-primary placeholder:text-text-muted focus:outline-none"
      />
      {#if query.trim()}
        <span class="shrink-0 text-[11px] text-text-muted">
          {#if searching}
            {i18n.t.searching}
          {:else if matches.length === 0}
            {i18n.t.noSearchResults}
          {:else}
            {i18n.t.searchResults(matchIdx + 1, matches.length)}
          {/if}
        </span>
      {/if}
      <button
        onclick={() => goToMatch(matchIdx - 1)}
        disabled={!matches.length}
        title={i18n.t.previousMatch}
        class="rounded p-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-30"
      ><ChevronUp size={13} /></button>
      <button
        onclick={() => goToMatch(matchIdx + 1)}
        disabled={!matches.length}
        title={i18n.t.nextMatch}
        class="rounded p-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-30"
      ><ChevronDown size={13} /></button>
      <button
        onclick={closeSearch}
        class="rounded p-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary"
      ><X size={13} /></button>
    </div>
  {/if}

  {#if uiStore.filterBarOpen}
    <GraphFilterBar />
  {/if}

  {#if picked.length > 1}
    <div class="flex items-center gap-2 border-b border-border bg-accent/10 px-3 py-1 text-xs" role="toolbar" aria-label={i18n.t.selectionActions}>
      <Layers size={13} class="shrink-0 text-accent" />
      <span class="min-w-0 flex-1 truncate text-text-primary">{i18n.t.nSelected(picked.length)}</span>
      <button onclick={batchCherryPick} class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <Cherry size={12} /> {i18n.t.cherryPickAction}
      </button>
      <button onclick={batchRevert} class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
        <Undo2 size={12} /> {i18n.t.revertAction}
      </button>
      <button
        onclick={batchSquash}
        disabled={!squash}
        title={squash ? i18n.t.squashSelected(picked.length) : i18n.t.squashNotContiguous}
        class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
      >
        <ListOrdered size={12} /> {i18n.t.squashAction}
      </button>
      {#if picked.length === 2}
        <button data-compare-selected onclick={compareTwo} class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
          <GitCompareArrows size={12} /> {i18n.t.compare}
        </button>
      {/if}
      <button onclick={clearSelection} title={i18n.t.clearSelection} aria-label={i18n.t.clearSelection} class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary">
        <X size={12} />
      </button>
    </div>
  {/if}

  <div
    bind:this={scrollContainer}
    bind:clientHeight={viewportHeight}
    onscroll={handleScroll}
    class="flex-1 overflow-y-auto"
  >
    {#if nodes.length > 0}
      <!-- Virtualized: only the rows around the viewport exist in the DOM. -->
      <div class="relative" style="height: {nodes.length * ROW_HEIGHT}px">
        {#each visibleRows as commit (commit.oid)}
          <CommitRow
            {commit}
            selected={repoStore.selectedCommit?.oid === commit.oid}
            multiSelected={multiSet.has(commit.oid)}
            bisect={bisectMarkOf(repoStore.activeRepo?.bisect ?? null, commit.oid)}
            matched={matchSet.has(commit.row)}
            ci={repoStore.activeRepo?.ci[commit.oid]}
            graphWidth={width}
            onclick={(e) => handleSelectCommit(commit, e)}
            oncontextmenu={(e) => openCommitMenu(e, commit)}
          />
        {/each}

        <GraphLanes {nodes} {edges} first={range.first} last={range.last} {width} {headOid} />
      </div>
    {:else if repoStore.isLoading}
      <LoadingState message={i18n.t.loadingCommits} />
    {:else}
      <div data-graph-empty class="flex items-center justify-center p-8 text-center text-text-muted">
        <!-- Nothing hidden and still nothing: a new repository. -->
        {repoStore.activeRepo && !isFiltered(repoStore.activeRepo.graphFilter) ? i18n.t.noCommitsYet : i18n.t.noCommitsFound}
      </div>
    {/if}

    {#if isLoadingMore}
      <div class="py-2 text-center text-xs text-text-muted">{i18n.t.loadingMore}</div>
    {/if}
  </div>

  {#if commitMenu}
    <ContextMenu x={commitMenu.x} y={commitMenu.y} onclose={closeCommitMenu}>
      {#if batchMenu}
      <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">{i18n.t.nSelected(picked.length)}</div>
      <div class="my-1 border-t border-border"></div>
      <ContextMenuItem label={i18n.t.cherryPickN(picked.length)} icon={Cherry} onclick={batchCherryPick} />
      <ContextMenuItem label={i18n.t.revertN(picked.length)} icon={Undo2} onclick={batchRevert} />
      {#if squash}
        <ContextMenuItem label={i18n.t.squashSelected(picked.length)} icon={ListOrdered} onclick={batchSquash} />
      {/if}
      {#if picked.length === 2}
        <ContextMenuItem label={i18n.t.compareTwo} icon={GitCompareArrows} onclick={compareTwo} />
      {/if}
      <ContextMenuItem label={i18n.t.copyAsPatch} icon={FileCode} onclick={handleCopyPatch} />
      <ContextMenuItem label={i18n.t.saveAsPatch} icon={FileDown} onclick={handleSavePatch} />
      <div class="my-1 border-t border-border"></div>
      <ContextMenuItem label={i18n.t.clearSelection} icon={X} onclick={() => { clearSelection(); closeCommitMenu(); }} />
      {:else}
      <div class="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">{commitMenu.commit.short_oid}</div>
      <div class="my-1 border-t border-border"></div>
      <ContextMenuItem label={i18n.t.createBranchLabel} icon={GitBranchPlus} onclick={handleCreateBranch} />
      <ContextMenuItem label={i18n.t.createTagLabel} icon={Tag} onclick={handleCreateTag} />
      <ContextMenuItem label={i18n.t.cherryPickCommit} icon={Cherry} onclick={handleCherryPick} />
      <ContextMenuItem label={i18n.t.revertCommitLabel} icon={Undo2} onclick={handleRevert} />
      <ContextMenuItem label={i18n.t.interactiveRebaseFromHere} icon={ListOrdered} onclick={handleInteractiveRebase} />
      {#if repoStore.hasStagedChanges && repoStore.activeRepo?.operation === "normal"}
        <ContextMenuItem label={i18n.t.fixupMenu} icon={Wrench} onclick={handleFixup} />
      {/if}
      {#if commitMenu.commit.oid !== repoStore.activeRepo?.head}
        <ContextMenuItem label={i18n.t.compareWithHead} icon={GitCompareArrows} onclick={compareWithHead} />
      {/if}
      <ContextMenuItem label={i18n.t.paletteAddWorktree} icon={FolderTree} onclick={() => commitAction(() => (uiStore.addWorktree = { start: commitMenu!.commit.oid }))} />
      <div class="my-1 border-t border-border"></div>
      {#if repoStore.activeRepo?.bisect}
        <ContextMenuItem label={i18n.t.bisectMarkGood} icon={ThumbsUp} onclick={() => commitAction(() => markBisect("good", commitMenu!.commit.oid))} />
        <ContextMenuItem label={i18n.t.bisectMarkBad} icon={ThumbsDown} onclick={() => commitAction(() => markBisect("bad", commitMenu!.commit.oid))} />
      {:else if commitMenu.commit.oid !== repoStore.activeRepo?.head}
        <ContextMenuItem label={i18n.t.bisectStartHere} icon={Crosshair} onclick={() => commitAction(() => startBisect(commitMenu!.commit.oid))} />
      {/if}
      <div class="my-1 border-t border-border"></div>
      <ContextMenuItem label={i18n.t.resetSoft} icon={RotateCcw} onclick={() => handleReset("soft")} />
      <ContextMenuItem label={i18n.t.resetMixed} icon={RotateCcw} onclick={() => handleReset("mixed")} />
      <ContextMenuItem label={i18n.t.resetHard} icon={RotateCcw} onclick={() => handleReset("hard")} danger />
      <div class="my-1 border-t border-border"></div>
      <ContextMenuItem label={i18n.t.copySha} icon={Copy} onclick={handleCopySha} />
      <ContextMenuItem label={i18n.t.copyAsPatch} icon={FileCode} onclick={handleCopyPatch} />
      <ContextMenuItem label={i18n.t.saveAsPatch} icon={FileDown} onclick={handleSavePatch} />
      {/if}
    </ContextMenu>
  {/if}
</main>

