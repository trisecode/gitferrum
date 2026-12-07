<script lang="ts">
  import { untrack, tick } from "svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { open as openUrl } from "@tauri-apps/plugin-shell";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { workspaceStore } from "$lib/stores/workspaces.svelte";
  import { trackerStore, type ConnectedTracker } from "$lib/stores/trackers.svelte";
  import { repoSummary, forgeRepo, forgePullRequests, forgeIssues, forgeViewer, trackerIssues } from "$lib/services/git";
  import { openAndLoadRepo, loadPullRequests } from "$lib/services/repo-actions";
  import { parseGitError } from "$lib/services/network";
  import { groupPullRequests, groupIssues, repoName, type Item } from "$lib/utils/launchpad";
  import { relativeTime } from "$lib/utils/time";
  import { accountLabel, trackerBranchName, trackerErrorCode } from "$lib/utils/trackers";
  import type { ForgeRepo, Issue, PullRequest, RepoSummary, TrackerIssue } from "$lib/types";
  import {
    X, Rocket, FolderGit2, Plus, Pencil, Trash2, FolderOpen, RefreshCw, Loader2, ExternalLink,
    GitBranch, GitPullRequest, CircleDot, ArrowUp, ArrowDown, TriangleAlert, Layers, GitBranchPlus, Plug, SquareCheck,
  } from "lucide-svelte";

  /** Repositories, pull requests and issues of a workspace (or of the open repositories). */
  interface Entry {
    summary: RepoSummary | null;
    missing: boolean;
    forge: ForgeRepo | null;
    viewer: string | null;
    prs: PullRequest[];
    issues: Issue[];
    needsAuth: boolean;
    loading: boolean;
  }

  /** Login per service host, asked once per session. */
  const viewers = new Map<string, Promise<string | null>>();

  let tab = $state<"repos" | "prs" | "issues">("repos");
  let entries = $state<Record<string, Entry>>({});
  let creating = $state(false);
  let newName = $state("");
  let renaming = $state(false);
  let renameValue = $state("");
  let confirmDelete = $state(false);
  let nameInput = $state<HTMLInputElement | null>(null);

  let workspace = $derived(workspaceStore.current);
  let paths = $derived(workspace ? workspace.paths : repoStore.openRepos.map((r) => r.repoPath));
  let pathsKey = $derived(paths.join("\0"));

  $effect(() => {
    void pathsKey;
    untrack(() => {
      for (const p of paths) void load(p);
    });
  });

  function loadAll() {
    for (const p of paths) void load(p);
    loadTrackers();
  }

  /** Assigned work on each connected tracker. */
  interface TrackerEntry {
    issues: TrackerIssue[];
    error: "auth" | "other" | null;
    loading: boolean;
  }
  let trackerEntries = $state<Record<string, TrackerEntry>>({});
  const trackerId = (a: ConnectedTracker) => `${a.kind}:${a.site}:${a.username}`;
  let accountsKey = $derived(trackerStore.accounts.map(trackerId).join("\0"));

  $effect(() => {
    void accountsKey;
    untrack(() => loadTrackers());
  });

  function loadTrackers() {
    for (const a of trackerStore.accounts) void loadTracker(a);
  }

  async function loadTracker(a: ConnectedTracker) {
    const id = trackerId(a);
    trackerEntries[id] = { issues: trackerEntries[id]?.issues ?? [], error: null, loading: true };
    const e = trackerEntries[id];
    try {
      e.issues = await trackerIssues({ kind: a.kind, site: a.site, username: a.username });
    } catch (err) {
      const code = trackerErrorCode(err);
      e.error = code === "auth" || code === "not-connected" ? "auth" : "other";
      e.issues = [];
    } finally {
      e.loading = false;
    }
  }

  let trackers = $derived(trackerStore.accounts.map((a) => ({ account: a, id: trackerId(a), e: trackerEntries[trackerId(a)] })));
  let trackerCount = $derived(trackers.reduce((n, t) => n + (t.e?.issues.length ?? 0), 0));

  function branchFor(issue: TrackerIssue) {
    const flow = repoStore.activeRepo?.flow;
    const prefix = flow?.initialized ? flow.config.feature : "";
    uiStore.createBranch = { startPoint: "", label: "HEAD", name: trackerBranchName(issue, prefix) };
    close();
  }

  function reconnect() {
    close();
    uiStore.settingsTab = "integrations";
    uiStore.settingsOpen = true;
  }

  async function load(path: string) {
    const prev = entries[path];
    entries[path] = { summary: prev?.summary ?? null, missing: false, forge: prev?.forge ?? null, viewer: prev?.viewer ?? null, prs: prev?.prs ?? [], issues: prev?.issues ?? [], needsAuth: false, loading: true };
    const e = entries[path];
    try {
      e.summary = await repoSummary(path);
    } catch {
      e.missing = true;
      e.loading = false;
      return;
    }
    try {
      e.forge = await forgeRepo(path);
      if (e.forge) {
        e.prs = await forgePullRequests(path);
        const host = e.forge.host;
        if (!viewers.has(host)) viewers.set(host, forgeViewer(path).catch(() => null));
        const [viewer, issues] = await Promise.all([viewers.get(host)!, forgeIssues(path).catch(() => [])]);
        e.viewer = viewer;
        e.issues = issues;
      }
    } catch (err) {
      if (parseGitError(err).code === "auth-required") e.needsAuth = true;
    } finally {
      e.loading = false;
    }
  }

  let shown = $derived(paths.map((p) => ({ path: p, name: repoName(p), e: entries[p] })));
  let loading = $derived(shown.some((r) => r.e?.loading) || trackers.some((t) => t.e?.loading));
  let prItems = $derived(
    shown.flatMap((r) => (r.e?.prs ?? []).map((item): Item<PullRequest> => ({ repo: r.path, label: r.name, viewer: r.e!.viewer, item }))),
  );
  let issueItems = $derived(
    shown.flatMap((r) => (r.e?.issues ?? []).map((item): Item<Issue> => ({ repo: r.path, label: r.name, viewer: r.e!.viewer, item }))),
  );
  let prs = $derived(groupPullRequests(prItems));
  let issues = $derived(groupIssues(issueItems));
  let signIn = $derived(shown.filter((r) => r.e?.needsAuth));
  let anyForge = $derived(shown.some((r) => r.e?.forge));

  function close() {
    uiStore.launchpadOpen = false;
  }

  /** Switch to the repository, opening it first if needed. */
  async function openAt(path: string) {
    if (repoStore.repos.has(path)) repoStore.switchTo(path);
    else await openAndLoadRepo(path);
    return repoStore.repos.get(path) ?? null;
  }

  async function goToRepo(path: string) {
    if (await openAt(path)) close();
  }

  async function reviewPr(i: Item<PullRequest>) {
    const repo = await openAt(i.repo);
    if (!repo) return;
    repo.prView = i.item.number;
    repo.fileView = null;
    uiStore.changesPanelOpen = false;
    uiStore.detailPaneOpen = true;
    close();
  }

  async function signInTo(path: string) {
    const repo = await openAt(path);
    if (!repo) return;
    await loadPullRequests(repo, { interactive: true });
    await load(path);
  }

  async function openAll() {
    for (const p of paths) {
      if (!repoStore.repos.has(p) && !entries[p]?.missing) await openAndLoadRepo(p);
    }
  }

  async function addRepo() {
    if (!workspace) return;
    const picked = await openDialog({ directory: true, multiple: false });
    const path = typeof picked === "string" ? picked : picked?.[0];
    if (!path) return;
    try {
      await repoSummary(path);
    } catch {
      toastStore.error(i18n.t.lpNotRepo);
      return;
    }
    workspaceStore.addRepo(workspace.id, path);
  }

  async function startCreate() {
    creating = true;
    newName = "";
    await tick();
    nameInput?.focus();
  }

  function create(e: Event) {
    e.preventDefault();
    if (!newName.trim()) return;
    const w = workspaceStore.create(newName, repoStore.openRepos.map((r) => r.repoPath));
    creating = false;
    toastStore.success(i18n.t.lpWorkspaceCreated(w.name));
  }

  function rename(e: Event) {
    e.preventDefault();
    if (workspace && renameValue.trim()) workspaceStore.rename(workspace.id, renameValue);
    renaming = false;
  }

  function select(id: string | null) {
    workspaceStore.select(id);
    renaming = false;
    confirmDelete = false;
  }

  const updated = (iso: string) => (iso ? relativeTime(Math.floor(Date.parse(iso) / 1000), i18n.t) : "");
  const changes = (s: RepoSummary) => s.staged + s.unstaged + s.untracked;
  const tabClass = (t: string) =>
    `flex items-center gap-1.5 border-b-2 px-3 py-2 text-xs ${tab === t ? "border-accent text-text-primary" : "border-transparent text-text-secondary hover:text-text-primary"}`;
</script>

{#snippet prRow(i: Item<PullRequest>)}
  <div data-lp-pr="{i.label}#{i.item.number}" class="group flex items-center gap-2 border-b border-border px-4 py-1.5 text-xs last:border-b-0 hover:bg-bg-hover">
    <button onclick={() => reviewPr(i)} class="flex min-w-0 flex-1 items-center gap-2 text-left">
      <GitPullRequest size={13} class="shrink-0 {i.item.draft ? 'text-text-muted' : 'text-diff-add'}" />
      <span class="shrink-0 rounded bg-bg-tertiary px-1.5 text-[10px] text-text-secondary">{i.label}</span>
      <span class="shrink-0 text-text-muted">#{i.item.number}</span>
      <span class="truncate text-text-primary">{i.item.title}</span>
      {#if i.item.draft}<span class="shrink-0 rounded border border-border px-1 text-[10px] text-text-muted">draft</span>{/if}
      <span class="ml-auto shrink-0 text-text-muted">{i.item.author} · {updated(i.item.updated_at)}</span>
    </button>
    <button onclick={() => openUrl(i.item.html_url)} title={i18n.t.openInBrowser} aria-label={i18n.t.openInBrowser} class="invisible shrink-0 rounded p-0.5 text-text-muted hover:text-text-primary group-hover:visible"><ExternalLink size={12} /></button>
  </div>
{/snippet}

{#snippet issueRow(i: Item<Issue>)}
  <button data-lp-issue="{i.label}#{i.item.number}" onclick={() => openUrl(i.item.html_url)} class="flex w-full items-center gap-2 border-b border-border px-4 py-1.5 text-left text-xs last:border-b-0 hover:bg-bg-hover">
    <CircleDot size={13} class="shrink-0 text-diff-add" />
    <span class="shrink-0 rounded bg-bg-tertiary px-1.5 text-[10px] text-text-secondary">{i.label}</span>
    <span class="shrink-0 text-text-muted">#{i.item.number}</span>
    <span class="truncate text-text-primary">{i.item.title}</span>
    {#each i.item.labels.slice(0, 3) as l}<span class="shrink-0 rounded border border-border px-1 text-[10px] text-text-muted">{l}</span>{/each}
    <span class="ml-auto shrink-0 text-text-muted">{i.item.author} · {updated(i.item.updated_at)}</span>
  </button>
{/snippet}

{#snippet trackerRow(issue: TrackerIssue)}
  <div data-lp-tracker-issue={issue.key} class="group flex items-center gap-2 border-b border-border px-4 py-1.5 text-xs last:border-b-0 hover:bg-bg-hover">
    <button onclick={() => openUrl(issue.url)} class="flex min-w-0 flex-1 items-center gap-2 text-left">
      <SquareCheck size={13} class="shrink-0 text-accent" />
      {#if issue.project}<span class="shrink-0 rounded bg-bg-tertiary px-1.5 text-[10px] text-text-secondary">{issue.project}</span>{/if}
      <span class="shrink-0 font-mono text-text-muted">{issue.kind === "azure" ? `#${issue.key}` : issue.key}</span>
      <span class="truncate text-text-primary">{issue.title}</span>
      {#if issue.issue_type}<span class="shrink-0 rounded border border-border px-1 text-[10px] text-text-muted">{issue.issue_type}</span>{/if}
      <span data-lp-status class="ml-auto shrink-0 text-text-muted">{issue.status}{issue.updated_at ? ` · ${updated(issue.updated_at)}` : ""}</span>
    </button>
    <button
      onclick={() => branchFor(issue)}
      disabled={!repoStore.activeRepo}
      data-lp-branch-from
      title={repoStore.activeRepo ? i18n.t.lpBranchFromIssue : i18n.t.lpNoRepoForBranch}
      aria-label={i18n.t.lpBranchFromIssue}
      class="shrink-0 rounded p-0.5 text-text-muted hover:text-accent disabled:opacity-40"
    ><GitBranchPlus size={13} /></button>
  </div>
{/snippet}

{#snippet group(id: string, title: string, count: number, rows: import("svelte").Snippet)}
  <div data-lp-group={id}>
    <div class="sticky top-0 z-10 flex items-center gap-2 border-b border-border bg-bg-secondary px-4 py-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">
      {title}<span>{count}</span>
    </div>
    {@render rows()}
  </div>
{/snippet}

<!-- Escape wherever the focus is (a button that just got disabled drops it). -->
<svelte:window onkeydown={(e) => e.key === "Escape" && !e.defaultPrevented && !creating && !renaming && close()} />

<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/50">
  <div role="dialog" aria-label={i18n.t.launchpad} data-launchpad class="flex h-[82vh] w-[1000px] max-w-[96vw] flex-col overflow-hidden rounded-lg border border-border bg-bg-secondary shadow-2xl">
    <div class="flex items-center justify-between border-b border-border px-4 py-2">
      <div class="flex items-center gap-2">
        <Rocket size={16} class="text-accent" />
        <span class="text-sm font-semibold text-text-primary">{i18n.t.launchpad}</span>
        <span class="text-xs text-text-muted">{i18n.t.launchpadHint}</span>
      </div>
      <button onclick={close} aria-label={i18n.t.close} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary"><X size={14} /></button>
    </div>

    <div class="flex min-h-0 flex-1">
      <!-- Workspaces -->
      <nav class="flex w-52 shrink-0 flex-col border-r border-border bg-bg-primary/40 py-2 text-xs">
        <button
          onclick={() => select(null)}
          data-lp-workspace=""
          class="flex items-center gap-2 px-3 py-1.5 text-left hover:bg-bg-hover"
          class:bg-bg-tertiary={!workspace}
          class:text-accent={!workspace}
        ><FolderGit2 size={13} />{i18n.t.lpOpenRepos}<span class="ml-auto text-text-muted">{repoStore.openRepos.length}</span></button>
        <div class="mt-3 flex items-center justify-between px-3 pb-1 text-[10px] font-semibold uppercase tracking-wider text-text-muted">
          {i18n.t.lpWorkspaces}
          <button onclick={startCreate} data-lp-new title={i18n.t.lpNewWorkspaceHint} aria-label={i18n.t.lpNewWorkspace} class="rounded p-0.5 hover:bg-bg-hover hover:text-text-primary"><Plus size={12} /></button>
        </div>
        {#each workspaceStore.list as w (w.id)}
          <button
            onclick={() => select(w.id)}
            data-lp-workspace={w.name}
            class="flex items-center gap-2 px-3 py-1.5 text-left hover:bg-bg-hover"
            class:bg-bg-tertiary={workspace?.id === w.id}
            class:text-accent={workspace?.id === w.id}
          ><Layers size={13} class="shrink-0" /><span class="truncate">{w.name}</span><span class="ml-auto text-text-muted">{w.paths.length}</span></button>
        {/each}
        {#if creating}
          <form onsubmit={create} class="px-2 py-1">
            <input
              bind:this={nameInput}
              bind:value={newName}
              data-lp-new-name
              aria-label={i18n.t.lpWorkspaceName}
              placeholder={i18n.t.lpWorkspaceName}
              onkeydown={(e) => e.key === "Escape" && (e.stopPropagation(), (creating = false))}
              onblur={() => !newName.trim() && (creating = false)}
              class="w-full rounded border border-border bg-bg-primary px-2 py-1 text-xs text-text-primary focus:border-accent focus:outline-none"
            />
            <p class="mt-1 text-[10px] text-text-muted">{i18n.t.lpNewWorkspaceHint}</p>
          </form>
        {/if}
      </nav>

      <!-- Content -->
      <section class="flex min-w-0 flex-1 flex-col">
        <div class="flex items-center gap-2 border-b border-border px-4 py-2">
          {#if workspace && renaming}
            <form onsubmit={rename} class="flex-1">
              <!-- svelte-ignore a11y_autofocus -->
              <input
                bind:value={renameValue}
                autofocus
                aria-label={i18n.t.lpWorkspaceName}
                onkeydown={(e) => e.key === "Escape" && (e.stopPropagation(), (renaming = false))}
                onblur={() => (renaming = false)}
                class="w-64 rounded border border-border bg-bg-primary px-2 py-1 text-sm text-text-primary focus:border-accent focus:outline-none"
              />
            </form>
          {:else}
            <span data-lp-title class="truncate text-sm font-semibold text-text-primary">{workspace?.name ?? i18n.t.lpOpenRepos}</span>
            {#if workspace}
              <button onclick={() => { renameValue = workspace!.name; renaming = true; }} title={i18n.t.lpRename} aria-label={i18n.t.lpRename} class="rounded p-1 text-text-muted hover:bg-bg-hover hover:text-text-primary"><Pencil size={12} /></button>
              {#if confirmDelete}
                <button onclick={() => { workspaceStore.remove(workspace!.id); confirmDelete = false; }} data-lp-delete-sure class="rounded bg-diff-remove px-2 py-0.5 text-[11px] text-white">{i18n.t.lpDeleteSure}</button>
                <button onclick={() => (confirmDelete = false)} class="rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
              {:else}
                <button onclick={() => (confirmDelete = true)} data-lp-delete title={i18n.t.lpDelete} aria-label={i18n.t.lpDelete} class="rounded p-1 text-text-muted hover:bg-bg-hover hover:text-diff-remove"><Trash2 size={12} /></button>
              {/if}
            {/if}
            <span class="flex-1"></span>
          {/if}
          {#if workspace}
            <button onclick={addRepo} data-lp-add class="flex items-center gap-1 rounded border border-border px-2 py-1 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary"><Plus size={12} />{i18n.t.lpAddRepo}</button>
            <button onclick={openAll} data-lp-open-all disabled={paths.every((p) => repoStore.repos.has(p))} class="flex items-center gap-1 rounded border border-border px-2 py-1 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"><FolderOpen size={12} />{i18n.t.lpOpenAll}</button>
          {/if}
          <button onclick={loadAll} disabled={loading} title={i18n.t.refresh} aria-label={i18n.t.refresh} class="rounded p-1 text-text-muted hover:bg-bg-hover hover:text-text-primary disabled:opacity-40">
            {#if loading}<Loader2 size={13} class="animate-spin" />{:else}<RefreshCw size={13} />{/if}
          </button>
        </div>

        <div class="flex border-b border-border px-2" role="tablist">
          <button role="tab" aria-selected={tab === "repos"} data-lp-tab="repos" onclick={() => (tab = "repos")} class={tabClass("repos")}><FolderGit2 size={12} />{i18n.t.lpRepos}<span class="text-text-muted">{paths.length}</span></button>
          <button role="tab" aria-selected={tab === "prs"} data-lp-tab="prs" onclick={() => (tab = "prs")} class={tabClass("prs")}>
            <GitPullRequest size={12} />{i18n.t.lpPrs}<span class="text-text-muted">{prItems.length}</span>
            {#if prs.review.length > 0}<span data-lp-review-count class="rounded-full bg-accent px-1.5 text-[10px] text-white">{prs.review.length}</span>{/if}
          </button>
          <button role="tab" aria-selected={tab === "issues"} data-lp-tab="issues" onclick={() => (tab = "issues")} class={tabClass("issues")}><CircleDot size={12} />{i18n.t.lpIssues}<span class="text-text-muted">{issueItems.length + trackerCount}</span></button>
        </div>

        {#if tab !== "repos" && signIn.length > 0}
          {#each signIn as r (r.path)}
            <div data-lp-sign-in={r.name} class="flex items-center gap-2 border-b border-border bg-yellow-500/10 px-4 py-1.5 text-[11px] text-yellow-300">
              <TriangleAlert size={12} class="shrink-0" />
              <span class="flex-1">{i18n.t.lpNeedsSignIn(r.name)}</span>
              <button onclick={() => signInTo(r.path)} class="rounded px-1.5 py-0.5 hover:bg-yellow-500/20">{i18n.t.lpSignIn}</button>
            </div>
          {/each}
        {/if}

        <div class="min-h-0 flex-1 overflow-y-auto">
          {#if tab === "repos"}
            {#each shown as r (r.path)}
              {@const s = r.e?.summary}
              {@const isOpen = repoStore.repos.has(r.path)}
              <div data-lp-repo={r.name} class="group flex items-center gap-3 border-b border-border px-4 py-2 text-xs hover:bg-bg-hover">
                <button onclick={() => goToRepo(r.path)} disabled={r.e?.missing} class="flex min-w-0 flex-1 items-center gap-3 text-left disabled:cursor-default">
                  <FolderGit2 size={15} class="shrink-0 {isOpen ? 'text-accent' : 'text-text-muted'}" />
                  <span class="flex w-48 min-w-0 shrink-0 flex-col">
                    <span class="truncate font-medium text-text-primary">{r.name}</span>
                    <span class="truncate text-[10px] text-text-muted" title={r.path}>{r.path}</span>
                  </span>
                  {#if r.e?.missing}
                    <span class="text-diff-remove">{i18n.t.lpMissing}</span>
                  {:else if s}
                    <span data-lp-branch class="flex w-40 min-w-0 shrink-0 items-center gap-1 text-text-secondary">
                      <GitBranch size={12} class="shrink-0" /><span class="truncate font-mono">{s.branch ?? i18n.t.lpDetached}</span>
                    </span>
                    <span data-lp-sync class="flex w-24 shrink-0 items-center gap-2 text-text-secondary">
                      {#if s.branch && !s.upstream}
                        <span class="text-text-muted">{i18n.t.lpNotPublished}</span>
                      {:else}
                        {#if s.ahead > 0}<span class="flex items-center text-accent"><ArrowUp size={11} />{s.ahead}</span>{/if}
                        {#if s.behind > 0}<span class="flex items-center text-yellow-300"><ArrowDown size={11} />{s.behind}</span>{/if}
                      {/if}
                    </span>
                    <span data-lp-changes class="w-28 shrink-0">
                      {#if s.conflicted > 0}
                        <span class="text-diff-remove">{i18n.t.lpConflicts(s.conflicted)}</span>
                      {:else if changes(s) > 0}
                        <span class="text-yellow-300">{i18n.t.lpChanged(changes(s))}</span>
                      {:else}
                        <span class="text-text-muted">{i18n.t.lpClean}</span>
                      {/if}
                    </span>
                    <span class="min-w-0 flex-1 truncate text-text-muted" title={s.subject ?? ""}>
                      {#if s.last_commit}{relativeTime(s.last_commit, i18n.t)} · {s.subject}{/if}
                    </span>
                  {:else}
                    <Loader2 size={12} class="animate-spin text-text-muted" />
                  {/if}
                </button>
                {#if workspace}
                  <button onclick={() => workspaceStore.removeRepo(workspace!.id, r.path)} data-lp-remove title={i18n.t.lpRemoveRepo} aria-label={i18n.t.lpRemoveRepo} class="invisible shrink-0 rounded p-0.5 text-text-muted hover:text-diff-remove group-hover:visible"><X size={12} /></button>
                {/if}
              </div>
            {:else}
              <p class="px-4 py-8 text-center text-xs text-text-muted">{workspace ? i18n.t.lpNoRepos : i18n.t.lpNoneOpen}</p>
            {/each}
          {:else if tab === "prs"}
            {#if prs.review.length > 0}
              {#snippet rows_review_prRow()}{#each prs.review as i (i.repo + i.item.number)}{@render prRow(i)}{/each}{/snippet}
              {@render group("review", i18n.t.lpReviewRequested, prs.review.length, rows_review_prRow)}
            {/if}
            {#if prs.mine.length > 0}
              {#snippet rows_mine_prRow()}{#each prs.mine as i (i.repo + i.item.number)}{@render prRow(i)}{/each}{/snippet}
              {@render group("mine", i18n.t.lpYours, prs.mine.length, rows_mine_prRow)}
            {/if}
            {#if prs.others.length > 0}
              {#snippet rows_others_prRow()}{#each prs.others as i (i.repo + i.item.number)}{@render prRow(i)}{/each}{/snippet}
              {@render group("others", i18n.t.lpOthers, prs.others.length, rows_others_prRow)}
            {/if}
            {#if prItems.length === 0 && !loading}
              <p class="px-4 py-8 text-center text-xs text-text-muted">{anyForge || signIn.length > 0 ? i18n.t.lpNoPrs : i18n.t.lpNoForge}</p>
            {/if}
          {:else}
            {#if issues.assigned.length > 0}
              {#snippet rows_assigned_issueRow()}{#each issues.assigned as i (i.repo + i.item.number)}{@render issueRow(i)}{/each}{/snippet}
              {@render group("assigned", i18n.t.lpAssigned, issues.assigned.length, rows_assigned_issueRow)}
            {/if}
            {#if issues.others.length > 0}
              {#snippet rows_others_issueRow()}{#each issues.others as i (i.repo + i.item.number)}{@render issueRow(i)}{/each}{/snippet}
              {@render group("others", i18n.t.lpOthers, issues.others.length, rows_others_issueRow)}
            {/if}
            {#each trackers as t (t.id)}
              {#if t.e?.error === "auth"}
                <div data-lp-tracker-auth={accountLabel(t.account)} class="flex items-center gap-2 border-b border-border bg-yellow-500/10 px-4 py-1.5 text-[11px] text-yellow-300">
                  <TriangleAlert size={12} class="shrink-0" />
                  <span class="flex-1">{i18n.t.lpTrackerReconnect(accountLabel(t.account))}</span>
                  <button onclick={reconnect} class="rounded px-1.5 py-0.5 hover:bg-yellow-500/20">{i18n.t.lpReconnect}</button>
                </div>
              {:else if t.e && t.e.issues.length > 0}
                {#snippet rows_tracker()}{#each t.e!.issues as issue (issue.key)}{@render trackerRow(issue)}{/each}{/snippet}
                {@render group(`tracker:${accountLabel(t.account)}`, accountLabel(t.account), t.e.issues.length, rows_tracker)}
              {/if}
            {/each}
            {#if issueItems.length === 0 && trackerCount === 0 && !loading}
              <p class="px-4 py-8 text-center text-xs text-text-muted">{anyForge || signIn.length > 0 || trackers.length > 0 ? i18n.t.lpNoIssues : i18n.t.lpNoForge}</p>
            {/if}
            {#if trackers.length === 0}
              <div class="flex justify-center py-3">
                <button onclick={reconnect} data-lp-connect-trackers class="flex items-center gap-1 text-[11px] text-accent hover:underline"><Plug size={11} />{i18n.t.lpConnectTrackers}</button>
              </div>
            {/if}
          {/if}
        </div>
      </section>
    </div>
  </div>
</div>
