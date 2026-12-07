<script lang="ts">
  import { untrack } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { refreshStashes, loadPullRequests } from "$lib/services/repo-actions";
  import PullRequestList from "./PullRequestList.svelte";
  import IssueList from "./IssueList.svelte";
  import SidebarSection from "./SidebarSection.svelte";
  import BranchList from "./BranchList.svelte";
  import RemoteList from "./RemoteList.svelte";
  import TagList from "./TagList.svelte";
  import StashList from "./StashList.svelte";
  import RepoSwitcher from "./RepoSwitcher.svelte";
  import WorktreeList from "./WorktreeList.svelte";
  import SubmoduleList from "./SubmoduleList.svelte";
  import LfsSection from "./LfsSection.svelte";
  import FlowSection from "./FlowSection.svelte";
  import { flowBranches, FLOW_KINDS } from "$lib/utils/flow";
  import { updateSubmodulesAction, syncSubmodulesAction, lfsActionWithToast } from "$lib/services/repo-tools";
  import { Brush, PanelLeftClose, PanelLeftOpen, Settings, SlidersHorizontal, RefreshCw, Plus, Download, Link2, GitBranchPlus } from "lucide-svelte";

  let localBranches = $derived(
    repoStore.branches.filter((b) => b.kind === "localbranch"),
  );
  let remoteBranches = $derived(
    repoStore.branches.filter((b) => b.kind === "remotebranch"),
  );
  let tags = $derived(
    repoStore.branches.filter((b) => b.kind === "tag"),
  );

  let flow = $derived(repoStore.activeRepo?.flow);
  let flowCount = $derived.by(() => {
    if (!flow?.initialized) return 0;
    const g = flowBranches(flow.config, localBranches.map((b) => b.name));
    return FLOW_KINDS.reduce((n, k) => n + g[k].length, 0);
  });

  let stashes = $derived(repoStore.activeRepo?.stashes ?? []);

  $effect(() => {
    // Load stashes when another repository becomes active.
    const repo = repoStore.activeRepo;
    if (repo) untrack(() => refreshStashes(repo));
  });

  // Pull requests and issues of the hosting service, once per repository opened.
  $effect(() => {
    const repo = repoStore.activeRepo;
    if (repo && repo.pullRequests === null && !repo.forgeNeedsAuth) loadPullRequests(repo);
  });
</script>

<aside class="flex flex-col overflow-hidden border-r border-border bg-bg-secondary">
  <!-- Header -->
  <div class="flex items-center justify-between p-2">
    {#if !uiStore.sidebarCollapsed}
      <span class="text-xs font-semibold uppercase tracking-wider text-text-muted">{i18n.t.appName}</span>
    {/if}
    <button
      onclick={() => uiStore.toggleSidebar()}
      class="rounded p-1 text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
    >
      {#if uiStore.sidebarCollapsed}
        <PanelLeftOpen size={16} />
      {:else}
        <PanelLeftClose size={16} />
      {/if}
    </button>
  </div>

  <!-- Content -->
  {#if !uiStore.sidebarCollapsed}
    <div class="flex-1 overflow-y-auto">
      <RepoSwitcher />

      <SidebarSection title={i18n.t.branches} count={localBranches.length}>
        {#snippet actions()}
          <button
            onclick={() => (uiStore.cleanupBranchesOpen = true)}
            data-cleanup-open
            title={i18n.t.cleanupTitle}
            aria-label={i18n.t.cleanupTitle}
            class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
          >
            <Brush size={12} />
          </button>
        {/snippet}
        <BranchList branches={localBranches} />
      </SidebarSection>

      {#if flow}
        <SidebarSection title={i18n.t.flow} count={flowCount}>
          {#snippet actions()}
            {#if flow?.initialized}
              <button
                onclick={() => (uiStore.flowDialog = { mode: "init" })}
                data-flow-settings
                title={i18n.t.flowSetup}
                aria-label={i18n.t.flowSetup}
                class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
              >
                <SlidersHorizontal size={12} />
              </button>
              <button
                onclick={() => (uiStore.flowDialog = { mode: "start", kind: "feature" })}
                data-flow-start
                title={i18n.t.flowStartFeature}
                aria-label={i18n.t.flowStartFeature}
                class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
              >
                <GitBranchPlus size={12} />
              </button>
            {/if}
          {/snippet}
          <FlowSection />
        </SidebarSection>
      {/if}

      <SidebarSection title={i18n.t.remotes} count={remoteBranches.length}>
        {#snippet actions()}
          <button
            onclick={() => (uiStore.remotesDialogOpen = true)}
            title={i18n.t.manageRemotes}
            class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
          >
            <SlidersHorizontal size={12} />
          </button>
        {/snippet}
        <RemoteList branches={remoteBranches} />
      </SidebarSection>

      {#if repoStore.activeRepo?.forge}
        <SidebarSection
          title={repoStore.activeRepo.forge.kind === "gitlab" ? i18n.t.mergeRequests : i18n.t.pullRequests}
          count={repoStore.activeRepo.pullRequests?.length ?? 0}
        >
          {#snippet actions()}
            <button
              onclick={() => loadPullRequests(repoStore.activeRepo, { interactive: true })}
              title={i18n.t.refresh}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            >
              <RefreshCw size={12} />
            </button>
            <button
              onclick={() => (uiStore.createPullRequestOpen = true)}
              disabled={!repoStore.currentBranch}
              title={i18n.t.createPullRequest}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary disabled:opacity-30"
            >
              <Plus size={12} />
            </button>
          {/snippet}
          <PullRequestList />
        </SidebarSection>
        {#if !repoStore.activeRepo.forgeNeedsAuth && (repoStore.activeRepo.issues?.length ?? 0) > 0}
          <SidebarSection title={i18n.t.issues} count={repoStore.activeRepo.issues?.length ?? 0}>
            <IssueList />
          </SidebarSection>
        {/if}
      {/if}

      <SidebarSection title={i18n.t.tags} count={tags.length}>
        <TagList {tags} />
      </SidebarSection>

      <SidebarSection title={i18n.t.stashes} count={stashes.length}>
        <StashList />
      </SidebarSection>

      {#if repoStore.activeRepo && repoStore.activeRepo.worktrees.length > 0}
        <SidebarSection title={i18n.t.worktrees} count={repoStore.activeRepo.worktrees.length}>
          {#snippet actions()}
            <button
              onclick={() => (uiStore.addWorktree = { start: "" })}
              title={i18n.t.addWorktree}
              aria-label={i18n.t.addWorktree}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            >
              <Plus size={12} />
            </button>
          {/snippet}
          <WorktreeList />
        </SidebarSection>
      {/if}

      {#if repoStore.activeRepo && repoStore.activeRepo.submodules.length > 0}
        <SidebarSection title={i18n.t.submodules} count={repoStore.activeRepo.submodules.length}>
          {#snippet actions()}
            <button
              onclick={() => updateSubmodulesAction()}
              title={i18n.t.updateAllSubmodules}
              aria-label={i18n.t.updateAllSubmodules}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            >
              <Download size={12} />
            </button>
            <button
              onclick={() => syncSubmodulesAction()}
              title={i18n.t.syncSubmodules}
              aria-label={i18n.t.syncSubmodules}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            >
              <Link2 size={12} />
            </button>
            <button
              onclick={() => (uiStore.addSubmoduleOpen = true)}
              title={i18n.t.addSubmodule}
              aria-label={i18n.t.addSubmodule}
              class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
            >
              <Plus size={12} />
            </button>
          {/snippet}
          <SubmoduleList />
        </SidebarSection>
      {/if}

      {#if repoStore.activeRepo?.lfs?.enabled}
        <SidebarSection title={i18n.t.lfs} count={repoStore.activeRepo.lfs.files.length}>
          {#snippet actions()}
            {#if repoStore.activeRepo?.lfs?.installed}
              <button
                onclick={() => lfsActionWithToast("pull")}
                title={i18n.t.lfsPull}
                aria-label={i18n.t.lfsPull}
                class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
              >
                <Download size={12} />
              </button>
              <button
                onclick={() => (uiStore.lfsTrackOpen = true)}
                title={i18n.t.lfsTrack}
                aria-label={i18n.t.lfsTrack}
                class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
              >
                <Plus size={12} />
              </button>
            {/if}
          {/snippet}
          <LfsSection />
        </SidebarSection>
      {/if}
    </div>
  {/if}

  <!-- Settings button at bottom -->
  <div class="border-t border-border p-2">
    <button
      onclick={() => (uiStore.settingsOpen = true)}
      class="flex w-full items-center gap-2 rounded px-2 py-1.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
      title={i18n.t.settingsTooltip}
    >
      <Settings size={14} />
      {#if !uiStore.sidebarCollapsed}
        <span>{i18n.t.settings}</span>
      {/if}
    </button>
  </div>
</aside>
