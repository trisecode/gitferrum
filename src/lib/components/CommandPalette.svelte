<script lang="ts">
  import { flowKindOf } from "$lib/utils/flow";
  import { openFlowFinish } from "$lib/services/flow";
  import { updateSubmodulesAction, lfsActionWithToast, stopBisect } from "$lib/services/repo-tools";
  import { identityStore } from "$lib/stores/identity.svelte";
  import { profileProblem } from "$lib/utils/profiles";
  import type { SavedProfile } from "$lib/types";
  import { tick } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { gitAction, listWorkFiles } from "$lib/services/git";
  import {
    fetchAction, pullAction, pushAction, undoAction, redoAction, describeUndo, openEditor,
    openAndLoadRepo, refreshRepo, refreshStashes, setGraphFilter, loadPullRequests,
  } from "$lib/services/repo-actions";
  import { EMPTY_FILTER, isFiltered } from "$lib/utils/graph-filter";
  import { fuzzyFilter } from "$lib/utils/fuzzy";
  import { shortcutsStore } from "$lib/stores/shortcuts.svelte";
  import { themeStore } from "$lib/stores/theme.svelte";
  import { openRepoInTerminal, revealInFileManager, revealLabel } from "$lib/services/tools";
  import type { ShortcutId } from "$lib/utils/keymap";
  import { issueBranchName } from "$lib/utils/forge";
  import { applyFixupsAction } from "$lib/services/fixup";
  import { Search, GitBranch, Zap, FolderGit2, GitCommitVertical, Clock, FileCode } from "lucide-svelte";

  type Group = "recent" | "action" | "branch" | "repo" | "commit" | "file";
  interface Command {
    id: string;
    label: string;
    group: Group;
    hint?: string;
    run: () => unknown;
    /** Keeps the palette open (it switches what it lists). */
    stay?: boolean;
  }

  const RECENT_KEY = "gitferrum-palette-recent";
  const MAX_RECENT = 5;
  /** Shortcut shown next to an action (undefined when it has none). */
  const key = (id: ShortcutId) => shortcutsStore.label(id) || undefined;

  let query = $state("");
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();

  function loadRecent(): string[] {
    try {
      const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
      return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
    } catch {
      return [];
    }
  }
  let recent = $state(loadRecent());
  /** The repository's files, loaded when the palette opens. */
  let files = $state<string[]>([]);
  /** How many file matches show among the commands. */
  const FILES_AMONG_COMMANDS = 8;

  async function popLatest() {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    try {
      await gitAction(repo.repoPath, "stash_pop", {});
      await refreshRepo();
      await refreshStashes(repo);
      toastStore.success(i18n.t.stashPopped);
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function checkout(branch: string) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    try {
      await gitAction(repo.repoPath, "checkout", { branch });
      await refreshRepo();
      toastStore.success(i18n.t.checkedOut(branch));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function useProfile(p: SavedProfile) {
    try {
      await identityStore.apply(p, "repo");
      toastStore.success(i18n.t.profileApplied(p.label || p.name));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function openRepository() {
    const selected = await open({ directory: true, multiple: false });
    const path = typeof selected === "string" ? selected : selected?.[0];
    if (path) await openAndLoadRepo(path);
  }

  let commands = $derived.by((): Command[] => {
    const repo = repoStore.activeRepo;
    const t = i18n.t;
    const out: Command[] = [];
    const action = (id: string, label: string, run: () => unknown, hint?: string) =>
      out.push({ id, label, group: "action", run, hint });

    if (repo) {
      action("fetch", t.fetch, () => fetchAction(), key("fetch"));
      action("pull", t.pull, () => pullAction(), key("pull"));
      action("push", t.push, () => pushAction(), key("push"));
      action("commit", t.paletteCommit, () => (uiStore.commitDialogOpen = true), key("commit"));
      action("new-branch", t.createBranchTitle, () => (uiStore.createBranch = { startPoint: "", label: "HEAD" }), key("newBranch"));
      action("merge", t.mergeBranches, () => (uiStore.mergeDialogOpen = {}));
      if (repo.undo) action("undo", t.undoTooltip(describeUndo(repo.undo)), () => undoAction(), key("undo"));
      if (repo.redo) action("redo", t.redoTooltip(describeUndo(repo.redo)), () => redoAction(), key("redo"));
      action("stash", t.paletteStash, () => (uiStore.stashDialog = { paths: [] }));
      action("stash-pop", t.palettePopStash, popLatest);
      action("apply-patch", t.applyPatchTitle, () => (uiStore.applyPatchOpen = true));
      action("search", t.searchCommits, () => uiStore.openSearch(), key("search"));
      action("filter", t.filterGraph, () => (uiStore.filterBarOpen = true), key("filter"));
      if (isFiltered(repo.graphFilter)) action("clear-filters", t.clearFilters, () => setGraphFilter(repo, { ...EMPTY_FILTER }));
      action("only-mine", t.filterMine, () => setGraphFilter(repo, { ...repo.graphFilter, mine: !repo.graphFilter.mine }));
      out.push({
        id: "edit-file",
        label: t.paletteEditFile,
        group: "action",
        hint: key("openFile"),
        stay: true,
        run: () => {
          uiStore.paletteFiles = true;
          query = "";
          tick().then(() => input?.focus());
        },
      });
      action("new-file", t.newFile, () => (uiStore.newFileOpen = true));
      action("changes", t.paletteShowChanges, () => (uiStore.changesPanelOpen = true), key("showChanges"));
      action("terminal", t.paletteToggleTerminal, () => (uiStore.terminalOpen = !uiStore.terminalOpen), key("toggleTerminal"));
      action("external-terminal", t.openExternalTerminal, () => openRepoInTerminal());
      action("reveal-repo", t.paletteRevealRepo(revealLabel()), () => revealInFileManager(""));
      action("remotes", t.manageRemotes, () => (uiStore.remotesDialogOpen = true));
      action("launchpad", t.launchpad, () => (uiStore.launchpadOpen = true), key("launchpad"));
      action("cleanup-branches", t.cleanupTitle, () => (uiStore.cleanupBranchesOpen = true));
      if (repo.flow?.initialized) {
        const flow = repo.flow.config;
        action("flow-feature", `${t.flow}: ${t.flowStartFeature}`, () => (uiStore.flowDialog = { mode: "start", kind: "feature" }));
        action("flow-release", `${t.flow}: ${t.flowStartRelease}`, () => (uiStore.flowDialog = { mode: "start", kind: "release" }));
        action("flow-hotfix", `${t.flow}: ${t.flowStartHotfix}`, () => (uiStore.flowDialog = { mode: "start", kind: "hotfix" }));
        const current = repoStore.currentBranch;
        if (current && flowKindOf(flow, current)) action("flow-finish", `${t.flow}: ${t.flowFinish(current)}`, () => openFlowFinish(current));
      } else if (repo.flow) {
        action("flow-setup", t.flowSetup, () => (uiStore.flowDialog = { mode: "init" }));
      }
      if (repo.fixups.length > 0) action("apply-fixups", t.fixupsPending(repo.fixups.length) + " · " + t.fixupsApply, () => applyFixupsAction());
      action("reflog", t.reflog, () => (uiStore.reflogOpen = true));
      action("worktree", t.paletteAddWorktree, () => (uiStore.addWorktree = { start: "" }));
      action("submodule-add", t.paletteAddSubmodule, () => (uiStore.addSubmoduleOpen = true));
      if (repo.submodules.length > 0) action("submodule-update", t.paletteUpdateSubmodules, () => updateSubmodulesAction());
      if (repo.lfs?.installed) {
        action("lfs-track", t.lfsTrack, () => (uiStore.lfsTrackOpen = true));
        if (repo.lfs.enabled) action("lfs-pull", t.paletteLfsPull, () => lfsActionWithToast("pull"));
      }
      if (repo.bisect) action("bisect-stop", t.bisectStop, () => stopBisect());
      if (repo.forge) {
        action("forge-refresh", t.paletteRefreshForge, () => loadPullRequests(repo, { interactive: true }));
        action("create-pr", t.paletteCreatePr, () => (uiStore.createPullRequestOpen = true));
        for (const pr of repo.pullRequests ?? []) {
          action(`pr:${pr.number}`, t.paletteReviewPr(pr.number, pr.title), () => {
            repo.prView = pr.number;
            repo.fileView = null;
            uiStore.changesPanelOpen = false;
            uiStore.detailPaneOpen = true;
          });
        }
        for (const issue of repo.issues ?? []) {
          action(`issue:${issue.number}`, t.paletteIssueBranch(issue.number, issue.title), () => {
            uiStore.createBranch = { startPoint: "", label: "HEAD", name: issueBranchName(issue) };
          });
        }
      }
      for (const p of identityStore.profiles) {
        if (p.id !== identityStore.current?.id && !profileProblem(p)) {
          action(`profile:${p.id}`, t.paletteProfile(p.label || p.name), () => useProfile(p));
        }
      }
    }
    action("open-repo", t.openRepository, openRepository, key("openRepo"));
    action("clone", t.cloneRepository, () => (uiStore.cloneDialogOpen = true));
    action("init", t.newRepository, () => (uiStore.initDialogOpen = true));
    action("sidebar", t.paletteToggleSidebar, () => uiStore.toggleSidebar(), key("toggleSidebar"));
    action("settings", t.settings, () => (uiStore.settingsOpen = true), key("settings"));
    action("theme", themeStore.resolved === "dark" ? t.paletteLightTheme : t.paletteDarkTheme, () =>
      themeStore.set(themeStore.resolved === "dark" ? "light" : "dark"),
    );
    action("shortcuts", t.paletteShortcuts, () => {
      uiStore.settingsTab = "shortcuts";
      uiStore.settingsOpen = true;
    });
    action("profiles", t.manageProfiles, () => {
      uiStore.settingsTab = "profiles";
      uiStore.settingsOpen = true;
    });
    action("ssh-keys", t.sshKeys, () => {
      uiStore.settingsTab = "ssh";
      uiStore.settingsOpen = true;
    });
    action("integrations", t.integrations, () => {
      uiStore.settingsTab = "integrations";
      uiStore.settingsOpen = true;
    });

    if (repo) {
      for (const b of repo.branches) {
        if (b.kind === "localbranch" && !b.is_head) {
          out.push({ id: `checkout:${b.name}`, label: t.paletteCheckout(b.name), group: "branch", run: () => checkout(b.name) });
        }
      }
      // A SHA-looking query jumps to that commit.
      const sha = query.trim();
      if (/^[0-9a-f]{4,40}$/i.test(sha)) {
        out.push({
          id: "goto-commit",
          label: t.paletteGoToCommit(sha),
          group: "commit",
          run: () => (uiStore.revealRequest = { oid: sha.toLowerCase(), seq: Date.now() }),
        });
      }
    }
    for (const r of repoStore.openRepos) {
      if (r !== repo) {
        out.push({ id: `repo:${r.repoPath}`, label: t.paletteSwitchRepo(r.displayName), group: "repo", run: () => repoStore.switchTo(r.repoPath) });
      }
    }
    return out;
  });

  let fileCommands = $derived(
    files.map((f): Command => ({ id: `file:${f}`, label: f, group: "file", run: () => openEditor(f) })),
  );

  let results = $derived.by(() => {
    if (uiStore.paletteFiles) return fuzzyFilter(fileCommands, query, (c) => c.label).slice(0, 200);
    const matched = fuzzyFilter(commands, query, (c) => c.label);
    if (query.trim()) return [...matched, ...fuzzyFilter(fileCommands, query, (c) => c.label).slice(0, FILES_AMONG_COMMANDS)];
    // Empty query: recently used first, then everything else.
    const byId = new Map(commands.map((c) => [c.id, c]));
    const rec = recent
      .map((id) => byId.get(id))
      .filter((c): c is Command => !!c)
      .map((c) => ({ item: { ...c, group: "recent" as Group }, match: { score: 0, indices: [] as number[] } }));
    const recIds = new Set(rec.map((r) => r.item.id));
    return [...rec, ...matched.filter((m) => !recIds.has(m.item.id))];
  });

  $effect(() => {
    query;
    active = 0;
  });

  $effect(() => {
    if (uiStore.paletteOpen) {
      query = "";
      recent = loadRecent();
      files = [];
      const repo = repoStore.activeRepo;
      if (repo) {
        listWorkFiles(repo.repoPath)
          .then((f) => (files = f))
          .catch(() => {});
      }
      tick().then(() => input?.focus());
    }
  });

  function close() {
    uiStore.paletteOpen = false;
    uiStore.paletteFiles = false;
  }

  function run(c: Command) {
    if (c.stay) {
      c.run();
      return;
    }
    close();
    recent = [c.id, ...recent.filter((id) => id !== c.id)].slice(0, MAX_RECENT);
    localStorage.setItem(RECENT_KEY, JSON.stringify(recent));
    c.run();
  }

  function scrollActive() {
    tick().then(() => list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      active = Math.min(active + 1, results.length - 1);
      scrollActive();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(active - 1, 0);
      scrollActive();
    } else if (e.key === "Enter") {
      e.preventDefault();
      const r = results[active];
      if (r) run(r.item);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }

  const groupLabel = (g: Group) =>
    ({
      recent: i18n.t.paletteRecent,
      action: i18n.t.paletteActions,
      branch: i18n.t.branches,
      repo: i18n.t.paletteRepositories,
      commit: i18n.t.paletteCommits,
      file: i18n.t.paletteFiles,
    })[g];
  const groupIcon = { recent: Clock, action: Zap, branch: GitBranch, repo: FolderGit2, commit: GitCommitVertical, file: FileCode };

  /** Label split into plain and matched parts. */
  function parts(label: string, indices: number[]): { text: string; hit: boolean }[] {
    const hits = new Set(indices);
    const out: { text: string; hit: boolean }[] = [];
    for (let i = 0; i < label.length; i++) {
      const hit = hits.has(i);
      const last = out[out.length - 1];
      if (last && last.hit === hit) last.text += label[i];
      else out.push({ text: label[i], hit });
    }
    return out;
  }
</script>

{#if uiStore.paletteOpen}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="fixed inset-0 z-[90] flex justify-center bg-black/40 pt-[12vh]" onclick={close}>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      role="dialog"
      aria-label={i18n.t.commandPalette}
      tabindex="-1"
      class="flex h-fit max-h-[60vh] w-[560px] max-w-[92vw] flex-col overflow-hidden rounded-lg border border-border bg-bg-secondary shadow-2xl"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="flex items-center gap-2 border-b border-border px-3 py-2">
        <Search size={15} class="shrink-0 text-text-muted" />
        <input
          bind:this={input}
          bind:value={query}
          onkeydown={onKeydown}
          placeholder={uiStore.paletteFiles ? i18n.t.paletteFilesPlaceholder : i18n.t.palettePlaceholder}
          role="combobox"
          aria-expanded="true"
          aria-controls="palette-list"
          aria-activedescendant={results[active] ? `palette-${active}` : undefined}
          spellcheck="false"
          class="min-w-0 flex-1 bg-transparent text-sm text-text-primary placeholder:text-text-muted focus:outline-none"
        />
        <kbd class="rounded border border-border px-1 text-[10px] text-text-muted">esc</kbd>
      </div>
      <div bind:this={list} id="palette-list" role="listbox" class="overflow-y-auto py-1">
        {#each results as { item, match }, i (item.group + item.id)}
          {#if i === 0 || results[i - 1].item.group !== item.group}
            <div class="px-3 pb-0.5 pt-2 text-[10px] font-semibold uppercase tracking-wider text-text-muted">{groupLabel(item.group)}</div>
          {/if}
          {@const Icon = groupIcon[item.group]}
          <div
            id="palette-{i}"
            role="option"
            aria-selected={i === active}
            tabindex="-1"
            onclick={() => run(item)}
            onmousemove={() => (active = i)}
            class="mx-1 flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm"
            class:bg-bg-hover={i === active}
            class:text-text-primary={i === active}
            class:text-text-secondary={i !== active}
          >
            <Icon size={13} class="shrink-0 text-text-muted" />
            <span class="min-w-0 flex-1 truncate">{#each parts(item.label, match.indices) as p}{#if p.hit}<span class="text-accent">{p.text}</span>{:else}{p.text}{/if}{/each}</span>
            {#if item.hint}<kbd class="shrink-0 text-[10px] text-text-muted">{item.hint}</kbd>{/if}
          </div>
        {:else}
          <div class="px-3 py-4 text-center text-xs text-text-muted">{i18n.t.paletteNoResults}</div>
        {/each}
      </div>
    </div>
  </div>
{/if}
