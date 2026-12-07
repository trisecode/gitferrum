<script lang="ts">
  import { untrack } from "svelte";
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { gitAction, getStatus, getFileDiff, amendCommit } from "$lib/services/git";
  import type { ChangeKind } from "$lib/types";
  import { refreshRepo, openConflictEditor, openFileView, ignoreAction, openEditor } from "$lib/services/repo-actions";
  import { ignoreChoices } from "$lib/utils/ignore";
  import { openFileInEditor, revealInFileManager, revealLabel } from "$lib/services/tools";
  import InputDialog from "./InputDialog.svelte";
  import { FilePlus, FileEdit, FileX, FileWarning, Check, X, ChevronDown, ChevronRight, PanelRightClose, Trash2, History, ScanEye, Lock, Sparkles, SearchCheck, CircleCheck, Archive, EyeOff, SquarePen, FolderSearch, FileCode, FilePlus2 } from "lucide-svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { identityStore } from "$lib/stores/identity.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import ContextMenuItem from "./ContextMenuItem.svelte";
  import AiWorking from "./ai/AiWorking.svelte";
  import { generateCommitMessage, reviewChanges, aiErrorMessage, isCancelled } from "$lib/services/ai";
  import type { ReviewFinding } from "$lib/types";
  import { reviews, commitDrafts, coAuthorDrafts } from "$lib/stores/changes.svelte";
  import CoAuthorPicker from "./CoAuthorPicker.svelte";
  import { withCoAuthors, type CoAuthor } from "$lib/utils/coauthors";
  import { hookFailure } from "$lib/utils/hooks";
  import { aiStore } from "$lib/stores/ai.svelte";

  /** The repository the message being written belongs to. */
  let draftRepo = repoStore.activeRepo?.repoPath ?? null;
  let commitMessage = $state(draftRepo ? (commitDrafts[draftRepo] ?? "") : "");
  // The message is kept per repository: switching repositories, or opening
  // a diff (which unmounts this panel) and coming back, keeps it.
  $effect(() => {
    const path = repoStore.activeRepo?.repoPath ?? null;
    untrack(() => {
      if (path === draftRepo) return;
      draftRepo = path;
      commitMessage = path ? (commitDrafts[path] ?? "") : "";
    });
  });
  $effect(() => {
    const message = commitMessage;
    untrack(() => {
      if (!draftRepo) return;
      if (message) commitDrafts[draftRepo] = message;
      else delete commitDrafts[draftRepo];
    });
  });
  /** Co-authors for the next commit, kept per repository like the message. */
  let coAuthors = $state<CoAuthor[]>(draftRepo ? [...(coAuthorDrafts[draftRepo] ?? [])] : []);
  let coAuthorsRepo = draftRepo;
  $effect(() => {
    const path = repoStore.activeRepo?.repoPath ?? null;
    const list = coAuthors;
    untrack(() => {
      if (path !== coAuthorsRepo) {
        coAuthorsRepo = path;
        coAuthors = path ? [...(coAuthorDrafts[path] ?? [])] : [];
        return;
      }
      if (!path) return;
      if (list.length > 0) coAuthorDrafts[path] = [...list];
      else delete coAuthorDrafts[path];
    });
  });
  let isCommitting = $state(false);
  let isAmend = $state(false);
  /** Sign the next commit; follows the identity's default until toggled. */
  let sign = $state(false);
  $effect(() => {
    sign = identityStore.signCommits;
  });
  let canSign = $derived(!!identityStore.identity?.signing_key || identityStore.signCommits);

  $effect(() => {
    if (isAmend) {
      const firstCommit = repoStore.commitGraph?.nodes[0];
      if (firstCommit) {
        commitMessage = firstCommit.message;
      }
    }
  });
  /** A message being written by Claude (its request id while it streams). */
  let aiRequest = $state<string | null>(null);
  let generating = $state(false);

  async function handleGenerate() {
    const repo = repoStore.activeRepo;
    if (!repo || generating) return;
    // What the user typed guides the message (e.g. "fixes #12").
    const hint = commitMessage.trim() || null;
    const before = commitMessage;
    generating = true;
    let streamed = "";
    try {
      const message = await generateCommitMessage(
        repo.repoPath,
        hint,
        aiPaths(),
        (t) => {
          streamed += t;
          commitMessage = streamed.trimStart();
        },
        (id) => (aiRequest = id),
      );
      commitMessage = message;
    } catch (e) {
      commitMessage = before;
      if (!isCancelled(e)) toastStore.error(aiErrorMessage(e));
    } finally {
      generating = false;
      aiRequest = null;
    }
  }

  function stopGenerating() {
    if (aiRequest) aiStore.cancel(aiRequest);
  }

  /** The last review of this repository's changes. */
  let review = $derived(repoStore.activeRepo ? (reviews[repoStore.activeRepo.repoPath] ?? null) : null);
  let reviewRequest = $state<string | null>(null);
  let reviewing = $state(false);

  async function handleReview() {
    const repo = repoStore.activeRepo;
    if (!repo || reviewing) return;
    reviewing = true;
    try {
      const findings = await reviewChanges(repo.repoPath, aiPaths(), (id) => (reviewRequest = id));
      reviews[repo.repoPath] = { findings, stale: false, signature: changeSignature() };
    } catch (e) {
      if (!isCancelled(e)) toastStore.error(aiErrorMessage(e));
    } finally {
      reviewing = false;
      reviewRequest = null;
    }
  }

  /** Which files are changed, and how: what a review saw. */
  function changeSignature(): string {
    return JSON.stringify([staged, unstaged, untracked]);
  }

  function clearReview() {
    const path = repoStore.activeRepo?.repoPath;
    if (path) delete reviews[path];
  }

  // A review describes the changes it saw: mark it once the list moves on
  // (a refresh that finds the same changes leaves it alone).
  $effect(() => {
    const sig = changeSignature();
    untrack(() => {
      if (review && !review.stale && sig !== review.signature) review.stale = true;
    });
  });

  /** Open the diff of a finding's file, wherever it is in the lists. */
  function openFinding(f: ReviewFinding) {
    if (!f.file) return;
    const s = staged.find((x) => x.path === f.file);
    if (s) return handleFileClick(s.path, "staged", s.old_path);
    const u = unstaged.find((x) => x.path === f.file);
    if (u) return handleFileClick(u.path, "unstaged", u.old_path);
    if (untracked.includes(f.file)) return handleFileClick(f.file, "untracked");
  }

  let selectedFiles = $state(new Set<string>());
  let stagedExpanded = $state(true);
  let unstagedExpanded = $state(true);
  let untrackedExpanded = $state(true);
  let selectedFilePath = $state<string | null>(null);
  let discardMenu = $state<{ x: number; y: number; path: string; isUntracked: boolean; staged: boolean } | null>(null);

  let staged = $derived(repoStore.status?.staged ?? []);
  let unstaged = $derived(repoStore.status?.unstaged ?? []);
  let untracked = $derived(repoStore.status?.untracked ?? []);

  /**
   * Files the message covers besides the staged ones: those selected (the
   * commit stages them), or every change when nothing is staged yet.
   */
  function aiPaths(): string[] | null {
    if (selectedFiles.size > 0) return Array.from(selectedFiles);
    if (staged.length > 0) return null;
    return [...unstaged.map((f) => f.path), ...untracked];
  }

  let canGenerate = $derived(!isAmend && staged.length + unstaged.length + untracked.length > 0);
  let conflicted = $derived(repoStore.status?.conflicted ?? []);
  let conflictedExpanded = $state(true);
  let totalChanges = $derived(staged.length + unstaged.length + untracked.length + conflicted.length);

  function statusIcon(status: string) {
    switch (status) {
      case "added": return FilePlus;
      case "deleted": return FileX;
      default: return FileEdit;
    }
  }

  function statusColor(status: string): string {
    switch (status) {
      case "added": return "text-diff-add";
      case "deleted": return "text-diff-remove";
      default: return "text-yellow-400";
    }
  }

  function toggleFile(path: string) {
    if (selectedFiles.has(path)) {
      selectedFiles.delete(path);
    } else {
      selectedFiles.add(path);
    }
    selectedFiles = new Set(selectedFiles);
  }

  function selectAllUnstaged() {
    const allPaths = [
      ...unstaged.map((f) => f.path),
      ...untracked,
    ];
    const allSelected = allPaths.every((p) => selectedFiles.has(p));
    if (allSelected) {
      allPaths.forEach((p) => selectedFiles.delete(p));
    } else {
      allPaths.forEach((p) => selectedFiles.add(p));
    }
    selectedFiles = new Set(selectedFiles);
  }

  async function handleStageSelected() {
    const repo = repoStore.activeRepo;
    if (!repo || selectedFiles.size === 0) return;
    try {
      await gitAction(repo.repoPath, "stage", { files: Array.from(selectedFiles) });
      repo.status = await getStatus(repo.repoPath);
      selectedFiles = new Set();
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleUnstageAll() {
    const repo = repoStore.activeRepo;
    if (!repo || staged.length === 0) return;
    try {
      await gitAction(repo.repoPath, "unstage", { files: staged.map((f) => f.path) });
      repo.status = await getStatus(repo.repoPath);
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleCommit() {
    const repo = repoStore.activeRepo;
    if (!repo || !commitMessage.trim()) return;

    // If there are selected unstaged files, stage them first
    if (selectedFiles.size > 0) {
      await gitAction(repo.repoPath, "stage", { files: Array.from(selectedFiles) });
    }

    // Need at least staged files to commit (unless amending)
    if (!isAmend) {
      const freshStatus = await getStatus(repo.repoPath);
      if (freshStatus.staged.length === 0) {
        toastStore.error(i18n.t.noStagedChanges);
        return;
      }
    }

    isCommitting = true;
    const path = repo.repoPath;
    const message = withCoAuthors(commitMessage.trim(), coAuthors);
    const amend = isAmend;
    const signed = canSign ? sign : undefined;
    try {
      await commitNow(path, message, amend, signed, false);
    } catch (e) {
      const output = hookFailure(e);
      if (output === null) {
        toastStore.error(String(e));
      } else {
        // A hook refused it: show all it printed, and offer to skip the hooks once.
        uiStore.hookFailure = {
          output,
          amend,
          skip: () => commitNow(path, message, amend, signed, true).catch((err) => toastStore.error(String(err))),
        };
      }
    } finally {
      isCommitting = false;
    }
  }

  async function commitNow(path: string, message: string, amend: boolean, signed: boolean | undefined, noVerify: boolean) {
    if (amend) {
      await amendCommit(path, message, signed, noVerify);
    } else {
      await gitAction(path, "commit", { message, sign: signed ?? null, noVerify });
    }

    commitMessage = "";
    coAuthors = [];
    selectedFiles = new Set();
    isAmend = false;
    clearReview();

    await refreshRepo();
    toastStore.success(amend ? i18n.t.commitAmended : i18n.t.commitCreated);
  }

  function openDiscardMenu(e: MouseEvent, path: string, isUntracked: boolean, staged = false) {
    e.preventDefault();
    discardMenu = { x: e.clientX, y: e.clientY, path, isUntracked, staged };
  }

  function showFileView(mode: "history" | "blame") {
    if (!discardMenu) return;
    const path = discardMenu.path;
    closeDiscardMenu();
    openFileView({ mode, path, rev: null });
  }

  /** The pattern dialog, filled with a pattern to edit. */
  let ignoreEdit = $state<string | null>(null);

  function ignore(pattern: string, untrack: string[] = []) {
    closeDiscardMenu();
    void ignoreAction(pattern, untrack);
  }

  function closeDiscardMenu() {
    discardMenu = null;
  }

  function handleDiscardFile() {
    if (!discardMenu) return;
    const { path, isUntracked } = discardMenu;
    closeDiscardMenu();
    if (isUntracked) {
      uiStore.discardFileConfirm = { paths: [], untrackedPaths: [path] };
    } else {
      uiStore.discardFileConfirm = { paths: [path], untrackedPaths: [] };
    }
  }

  /** Show the diff of one file in the detail pane. */
  async function handleFileClick(path: string, kind: ChangeKind, oldPath: string | null = null) {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    selectedFilePath = path;
    try {
      repo.diff = await getFileDiff(repo.repoPath, path, kind, oldPath, uiStore.ignoreWhitespace);
      repo.diffContext = { kind, path, oldPath };
      repo.conflictPath = null;
      repo.selectedCommit = null;
      repo.fileView = null;
      repo.prView = null;
      repo.stashView = null;
      uiStore.openDetailPane();
    } catch (e) {
      toastStore.error(String(e));
    }
  }
</script>

<aside class="flex flex-col overflow-hidden border-l border-border bg-bg-secondary">
  <!-- Header -->
  <div class="flex items-center justify-between border-b border-border px-3 py-1.5">
    <span class="text-xs font-semibold uppercase tracking-wider text-text-muted">
      {i18n.t.changes}
      {#if totalChanges > 0}
        <span class="font-normal">({totalChanges})</span>
      {/if}
    </span>
    <div class="flex-1"></div>
    <button
      data-new-file
      onclick={() => (uiStore.newFileOpen = true)}
      title={i18n.t.newFileTitle}
      aria-label={i18n.t.newFileTitle}
      class="rounded p-1 text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
    >
      <FilePlus2 size={14} />
    </button>
    {#if staged.length + unstaged.length + untracked.length > 0}
      <button
        data-stash-open
        onclick={() => (uiStore.stashDialog = { paths: Array.from(selectedFiles) })}
        title={i18n.t.stashTitle}
        aria-label={i18n.t.stashTitle}
        class="rounded p-1 text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
      >
        <Archive size={14} />
      </button>
    {/if}
    <button
      onclick={() => (uiStore.changesPanelOpen = false)}
      class="rounded p-1 text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
    >
      <PanelRightClose size={14} />
    </button>
  </div>

  <!-- File lists -->
  <div class="flex-1 overflow-y-auto">
    <!-- Conflicted -->
    {#if conflicted.length > 0}
      <div class="border-b border-border">
        <button
          onclick={() => (conflictedExpanded = !conflictedExpanded)}
          class="flex w-full items-center gap-1 px-3 py-1.5 text-xs font-semibold uppercase tracking-wider text-diff-remove hover:bg-bg-hover"
        >
          {#if conflictedExpanded}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
          <span class="flex-1 text-left">{i18n.t.conflictFiles} ({conflicted.length})</span>
        </button>
        {#if conflictedExpanded}
          {#each conflicted as path}
            <button
              onclick={() => { selectedFilePath = path; openConflictEditor(path); }}
              class="flex w-full items-center gap-2 px-4 py-1 text-xs transition-colors hover:bg-bg-hover"
              class:bg-bg-tertiary={repoStore.activeRepo?.conflictPath === path}
              title={i18n.t.resolveConflict}
            >
              <FileWarning size={12} class="shrink-0 text-diff-remove" />
              <span class="flex-1 truncate text-left text-text-primary">{path}</span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}

    <!-- Staged -->
    {#if staged.length > 0}
      <div class="border-b border-border">
        <div class="flex w-full items-center gap-1 px-3 py-1.5 text-xs font-semibold uppercase tracking-wider text-diff-add">
          <button onclick={() => (stagedExpanded = !stagedExpanded)} class="flex flex-1 items-center gap-1 hover:opacity-80">
            {#if stagedExpanded}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
            <span class="flex-1 text-left">{i18n.t.staged} ({staged.length})</span>
          </button>
          <button
            onclick={handleUnstageAll}
            class="text-[10px] font-normal normal-case tracking-normal text-text-muted hover:text-text-primary"
          >
            {i18n.t.unstageAll}
          </button>
        </div>
        {#if stagedExpanded}
          {#each staged as file}
            {@const Icon = statusIcon(file.status)}
            <button
              onclick={() => handleFileClick(file.path, "staged", file.old_path)}
              oncontextmenu={(e) => openDiscardMenu(e, file.path, false, true)}
              class="flex w-full items-center gap-2 px-4 py-1 text-xs transition-colors hover:bg-bg-hover"
              class:bg-bg-tertiary={selectedFilePath === file.path}
              title={file.old_path ? `${file.old_path} → ${file.path}` : file.path}
            >
              <Icon size={12} class={statusColor(file.status)} />
              <span class="flex-1 truncate text-left text-text-primary">
                {#if file.old_path}<span class="text-text-muted">{file.old_path} → </span>{/if}{file.path}
              </span>
              <span class="text-[10px] text-diff-add">{i18n.t.stagedBadge}</span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}

    <!-- Unstaged -->
    {#if unstaged.length > 0}
      <div class="border-b border-border">
        <div class="flex w-full items-center gap-1 px-3 py-1.5 text-xs font-semibold uppercase tracking-wider text-yellow-400">
          <button onclick={() => (unstagedExpanded = !unstagedExpanded)} class="flex flex-1 items-center gap-1 hover:opacity-80">
            {#if unstagedExpanded}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
            <span class="flex-1 text-left">{i18n.t.modified} ({unstaged.length})</span>
          </button>
          <button
            onclick={selectAllUnstaged}
            class="text-[10px] font-normal normal-case tracking-normal text-text-muted hover:text-text-primary"
          >
            {i18n.t.selectAll}
          </button>
          <button
            onclick={() => (uiStore.discardAllConfirm = true)}
            title={i18n.t.discardAllChanges}
            class="rounded p-0.5 text-text-muted transition-colors hover:bg-bg-hover hover:text-diff-remove"
          >
            <Trash2 size={12} />
          </button>
        </div>
        {#if unstagedExpanded}
          {#each unstaged as file}
            {@const Icon = statusIcon(file.status)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="flex w-full items-center gap-2 px-4 py-1 text-xs transition-colors hover:bg-bg-hover"
              oncontextmenu={(e) => openDiscardMenu(e, file.path, false)}
            >
              <input
                type="checkbox"
                checked={selectedFiles.has(file.path)}
                onchange={() => toggleFile(file.path)}
                class="accent-accent h-3 w-3"
              />
              <Icon size={12} class={statusColor(file.status)} />
              <button
                onclick={() => handleFileClick(file.path, "unstaged", file.old_path)}
                class="flex-1 truncate text-left text-text-primary hover:underline"
                class:font-medium={selectedFilePath === file.path}
              >
                {file.path}
              </button>
            </div>
          {/each}
        {/if}
      </div>
    {/if}

    <!-- Untracked -->
    {#if untracked.length > 0}
      <div class="border-b border-border">
        <div class="flex w-full items-center gap-1 px-3 py-1.5 text-xs font-semibold uppercase tracking-wider text-text-muted">
          <button onclick={() => (untrackedExpanded = !untrackedExpanded)} class="flex flex-1 items-center gap-1 hover:opacity-80">
            {#if untrackedExpanded}<ChevronDown size={12} />{:else}<ChevronRight size={12} />{/if}
            <span class="flex-1 text-left">{i18n.t.untracked} ({untracked.length})</span>
          </button>
          <!-- The modified section's button selects these too. -->
          {#if unstaged.length === 0}
            <button
              onclick={selectAllUnstaged}
              class="text-[10px] font-normal normal-case tracking-normal text-text-muted hover:text-text-primary"
            >
              {i18n.t.selectAll}
            </button>
          {/if}
        </div>
        {#if untrackedExpanded}
          {#each untracked as path}
            <label
              class="flex w-full cursor-pointer items-center gap-2 px-4 py-1 text-xs transition-colors hover:bg-bg-hover"
              oncontextmenu={(e) => openDiscardMenu(e, path, true)}
            >
              <input
                type="checkbox"
                checked={selectedFiles.has(path)}
                onchange={() => toggleFile(path)}
                class="accent-accent h-3 w-3"
              />
              <FilePlus size={12} class="text-text-muted" />
              <button
                onclick={(e) => { e.preventDefault(); handleFileClick(path, "untracked"); }}
                class="flex-1 truncate text-left text-text-primary hover:underline"
                class:font-medium={selectedFilePath === path}
              >
                {path}
              </button>
            </label>
          {/each}
        {/if}
      </div>
    {/if}

    {#if totalChanges === 0}
      <div class="flex items-center justify-center p-6 text-xs text-text-muted">
        {i18n.t.noChanges}
      </div>
    {/if}
  </div>

  <!-- Context menu for discard -->
  {#if discardMenu}
    <ContextMenu x={discardMenu.x} y={discardMenu.y} onclose={closeDiscardMenu}>
      {@const menuPath = discardMenu.path}
      <ContextMenuItem label={i18n.t.editFile} icon={FileCode} onclick={() => (openEditor(menuPath), closeDiscardMenu())} />
      <ContextMenuItem label={i18n.t.openInEditor} icon={SquarePen} onclick={() => (openFileInEditor(menuPath), closeDiscardMenu())} />
      <ContextMenuItem label={revealLabel()} icon={FolderSearch} onclick={() => (revealInFileManager(menuPath), closeDiscardMenu())} />
      <div class="my-1 border-t border-border"></div>
      {#if !discardMenu.isUntracked}
        <ContextMenuItem label={i18n.t.fileHistory} icon={History} onclick={() => showFileView("history")} />
        <ContextMenuItem label={i18n.t.blame} icon={ScanEye} onclick={() => showFileView("blame")} />
      {/if}
      {#if !discardMenu.isUntracked}<div class="my-1 border-t border-border"></div>{/if}
      {#if discardMenu.isUntracked}
        {@const path = discardMenu.path}
        {#each ignoreChoices(path) as c}
          <ContextMenuItem
            label={c.kind === "file" ? i18n.t.ignoreFile : c.kind === "extension" ? i18n.t.ignoreExtension(c.ext) : i18n.t.ignoreFolder(c.folder)}
            icon={EyeOff}
            onclick={() => ignore(c.pattern)}
          />
        {/each}
        <ContextMenuItem
          label={i18n.t.ignorePattern}
          icon={EyeOff}
          onclick={() => {
            ignoreEdit = ignoreChoices(path)[0].pattern;
            closeDiscardMenu();
          }}
        />
      {:else}
        {@const path = discardMenu.path}
        <ContextMenuItem label={i18n.t.ignoreAndUntrack} icon={EyeOff} onclick={() => ignore(ignoreChoices(path)[0].pattern, [path])} />
      {/if}
      {#if !discardMenu.staged}
        <div class="my-1 border-t border-border"></div>
        <ContextMenuItem label={i18n.t.discardChanges} icon={Trash2} onclick={handleDiscardFile} danger />
      {/if}
    </ContextMenu>
  {/if}

  {#if ignoreEdit !== null}
    <InputDialog
      title={i18n.t.ignorePatternTitle}
      submitLabel={i18n.t.ignoreSubmit}
      fields={[{ id: "pattern", label: i18n.t.ignorePatternLabel, value: ignoreEdit, hint: i18n.t.ignorePatternHint, required: true, mono: true }]}
      onsubmit={(v) => ignoreAction(v.pattern)}
      oncancel={() => (ignoreEdit = null)}
    />
  {/if}

  <!-- Commit area -->
  <div class="border-t border-border p-3">
    {#if selectedFiles.size > 0}
      <button
        onclick={handleStageSelected}
        class="mb-2 w-full rounded bg-bg-tertiary px-3 py-1.5 text-xs text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
      >
        {i18n.t.stageNFiles(selectedFiles.size)}
      </button>
    {/if}

    <div class="relative">
      <textarea
        bind:value={commitMessage}
        placeholder={i18n.t.commitMessage}
        rows={3}
        readonly={generating}
        data-commit-message
        class="w-full resize-none rounded border border-border bg-bg-primary py-2 pl-3 pr-8 text-xs text-text-primary placeholder:text-text-muted focus:border-accent focus:outline-none"
        class:ai-working={generating}
      ></textarea>
      {#if generating}
        <div class="absolute bottom-2.5 right-1.5">
          <AiWorking label={i18n.t.aiPrWriting} onstop={stopGenerating} stopAttr="data-ai-stop" size="xs" />
        </div>
      {:else}
        <button
          onclick={handleGenerate}
          disabled={!canGenerate}
          data-ai-generate
          title={isAmend ? i18n.t.aiNotForAmend : canGenerate ? i18n.t.aiGenerateMessage(aiStore.label()) : i18n.t.aiNoChanges}
          aria-label={i18n.t.aiGenerateMessage(aiStore.label())}
          class="absolute right-1.5 top-1.5 rounded p-1 text-text-muted hover:bg-bg-hover hover:text-accent disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-text-muted"
        ><Sparkles size={12} /></button>
      {/if}
    </div>

    <div data-coauthors class="mt-1 flex flex-wrap items-center gap-1">
      <CoAuthorPicker bind:value={coAuthors} />
      {#each coAuthors as a (a.email)}
        <span data-coauthor={a.email} title={`${a.name} <${a.email}>`} class="flex max-w-full items-center gap-1 rounded bg-bg-tertiary py-0.5 pl-1.5 pr-0.5 text-[11px] text-text-primary">
          <span class="truncate">{a.name}</span>
          <button
            onclick={() => (coAuthors = coAuthors.filter((c) => c.email !== a.email))}
            aria-label={i18n.t.coAuthorsRemove(a.name)}
            class="rounded p-0.5 text-text-muted hover:bg-bg-hover hover:text-text-primary"
          ><X size={10} /></button>
        </span>
      {/each}
    </div>

    <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1">
      <label class="flex items-center gap-2 whitespace-nowrap text-xs text-text-secondary cursor-pointer">
        <input type="checkbox" bind:checked={isAmend} class="accent-accent h-3 w-3" />
        {i18n.t.amendLastCommit}
      </label>
      {#if canSign}
        <label class="flex items-center gap-1.5 whitespace-nowrap text-xs text-text-secondary cursor-pointer" title={i18n.t.signCommitHint}>
          <input type="checkbox" bind:checked={sign} data-sign-toggle class="accent-accent h-3 w-3" />
          <Lock size={10} />
          {i18n.t.signCommit}
        </label>
      {/if}
      <div class="flex-1"></div>
      {#if reviewing}
        <AiWorking label={i18n.t.aiReviewing} onstop={() => reviewRequest && aiStore.cancel(reviewRequest)} stopAttr="data-ai-review-stop" size="xs" />
      {:else}
        <button
          onclick={handleReview}
          disabled={!canGenerate || generating}
          data-ai-review
          title={isAmend ? i18n.t.aiNotForAmend : canGenerate ? i18n.t.aiReviewHint(aiStore.label()) : i18n.t.aiNoChanges}
          class="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-text-secondary hover:bg-bg-hover hover:text-accent disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:text-text-secondary"
        ><SearchCheck size={11} /> {i18n.t.aiReview}</button>
      {/if}
    </div>

    {#if review}
      <div data-ai-review-result class="mt-2 max-h-48 overflow-y-auto rounded border border-border bg-bg-primary text-[11px]" class:opacity-60={review.stale}>
        <div class="flex items-center gap-1.5 border-b border-border px-2 py-1 text-text-muted">
          <SearchCheck size={11} />
          <span class="flex-1">{review.stale ? i18n.t.aiReviewStale : i18n.t.aiReviewTitle(review.findings.length)}</span>
          <button onclick={clearReview} title={i18n.t.close} aria-label={i18n.t.close} class="rounded p-0.5 hover:bg-bg-hover hover:text-text-primary"><X size={11} /></button>
        </div>
        {#if review.findings.length === 0}
          <div data-ai-review-clean class="flex items-center gap-1.5 px-2 py-1.5 text-diff-add"><CircleCheck size={12} /> {i18n.t.aiReviewClean}</div>
        {:else}
          {#each review.findings as f}
            <button
              data-ai-finding={f.severity}
              onclick={() => openFinding(f)}
              disabled={!f.file}
              class="flex w-full items-start gap-1.5 border-b border-border/60 px-2 py-1.5 text-left last:border-0 enabled:hover:bg-bg-hover"
            >
              <span
                class="mt-px shrink-0 rounded px-1 text-[9px] font-semibold uppercase"
                class:bg-diff-remove-bg={f.severity === "high"}
                class:text-diff-remove={f.severity === "high"}
                class:bg-yellow-400={f.severity === "medium"}
                class:text-black={f.severity === "medium"}
                class:bg-bg-tertiary={f.severity === "low"}
                class:text-text-muted={f.severity === "low"}
              >{i18n.t.aiSeverity[f.severity]}</span>
              <span class="min-w-0 flex-1">
                {#if f.file}<span class="font-mono text-text-muted">{f.file}{f.line ? `:${f.line}` : ""}</span><br />{/if}
                <span class="text-text-primary">{f.message}</span>
              </span>
            </button>
          {/each}
        {/if}
      </div>
    {/if}

    <button
      onclick={handleCommit}
      disabled={generating || !commitMessage.trim() || (!isAmend && staged.length === 0 && selectedFiles.size === 0) || isCommitting}
      class="mt-2 flex w-full items-center justify-center gap-1 rounded bg-accent px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-accent-hover disabled:opacity-40"
    >
      <Check size={13} />
      {isCommitting ? i18n.t.committing : (isAmend ? i18n.t.amend : i18n.t.commit)}
    </button>
  </div>
</aside>
