<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import CommitDetail from "./CommitDetail.svelte";
  import FileList from "./FileList.svelte";
  import DiffView from "./DiffView.svelte";
  import ConflictEditor from "./ConflictEditor.svelte";
  import FileHistoryView from "../history/FileHistoryView.svelte";
  import BlameView from "../history/BlameView.svelte";
  import PullRequestView from "./PullRequestView.svelte";
  import CompareView from "./CompareView.svelte";
  import StashView from "./StashView.svelte";
  import FileEditor from "../editor/FileEditor.svelte";
  import { X, ArrowLeft } from "lucide-svelte";
  import { i18n } from "$lib/stores/i18n.svelte";

  /** The comparison shows unless a commit or a working-copy file replaced it. */
  let comparing = $derived(
    !!repoStore.activeRepo?.compare &&
      !repoStore.activeRepo.selectedCommit &&
      !repoStore.activeRepo.diffContext &&
      !repoStore.activeRepo.conflictPath &&
      !repoStore.activeRepo.fileView &&
      !repoStore.activeRepo.prView,
  );
  /** Likewise for a stash. */
  let stashing = $derived(
    !!repoStore.activeRepo?.stashView &&
      !repoStore.activeRepo.selectedCommit &&
      !repoStore.activeRepo.diffContext &&
      !repoStore.activeRepo.conflictPath &&
      !repoStore.activeRepo.fileView &&
      !repoStore.activeRepo.prView,
  );

  function backToCompare() {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    repo.selectedCommit = null;
    repo.diff = null;
  }
</script>

<aside class="flex flex-col overflow-hidden border-l border-border bg-bg-secondary">
  <div class="flex items-center justify-between border-b border-border px-3 py-1.5">
    <span class="text-xs font-semibold uppercase tracking-wider text-text-muted">
      {repoStore.activeRepo?.conflictPath
        ? i18n.t.resolveConflict
        : repoStore.activeRepo?.fileView
          ? repoStore.activeRepo.fileView.mode === "blame" ? i18n.t.blame : repoStore.activeRepo.fileView.mode === "edit" ? i18n.t.editFile : i18n.t.fileHistory
          : repoStore.activeRepo?.prView
            ? repoStore.activeRepo.forge?.kind === "gitlab" ? i18n.t.mergeRequests : i18n.t.pullRequests
            : comparing
              ? i18n.t.compare
              : stashing
                ? i18n.t.stashDetail
                : i18n.t.details}
    </span>
    <button
      onclick={() => {
        uiStore.detailPaneOpen = false;
        if (repoStore.activeRepo) {
          repoStore.activeRepo.selectedCommit = null;
          repoStore.activeRepo.diff = null;
          repoStore.activeRepo.diffContext = null;
          repoStore.activeRepo.conflictPath = null;
          repoStore.activeRepo.fileView = null;
          repoStore.activeRepo.prView = null;
          repoStore.activeRepo.compare = null;
          repoStore.activeRepo.stashView = null;
        }
      }}
      class="rounded p-1 text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary"
    >
      <X size={14} />
    </button>
  </div>

  {#if repoStore.activeRepo?.fileView && !repoStore.activeRepo.conflictPath}
    {@const view = repoStore.activeRepo.fileView}
    <div class="min-h-0 flex-1">
      {#if view.mode === "edit"}
        {#key `${repoStore.activeRepo.repoPath}\0${view.path}`}
          <FileEditor path={view.path} />
        {/key}
      {:else if view.mode === "blame"}
        <BlameView path={view.path} rev={view.rev} />
      {:else}
        <FileHistoryView path={view.path} />
      {/if}
    </div>
  {:else if repoStore.activeRepo?.prView && !repoStore.activeRepo.conflictPath}
    <div class="flex-1 overflow-y-auto">
      <PullRequestView number={repoStore.activeRepo.prView} />
    </div>
  {:else}
  <div class="flex-1 overflow-y-auto">
    {#if repoStore.activeRepo?.conflictPath}
      <ConflictEditor />
    {:else}
    {#if stashing && repoStore.activeRepo?.stashView}
      {@const view = repoStore.activeRepo.stashView}
      <StashView stash={view.stash} error={view.error} />
      {#if view.diff}
        <FileList files={view.diff.files} stats={view.diff.stats} />
        <DiffView
          files={view.diff.files}
          context={null}
          source={{ kind: "compare", from: `${view.stash.oid}^1`, to: view.stash.oid }}
        />
      {/if}
    {:else if comparing && repoStore.activeRepo?.compare}
      {@const compare = repoStore.activeRepo.compare}
      <CompareView {compare} />
      {#if compare.result && compare.result.diff.files.length > 0}
        <FileList files={compare.result.diff.files} stats={compare.result.diff.stats} />
        <DiffView
          files={compare.result.diff.files}
          context={null}
          source={{ kind: "compare", from: compare.result.from, to: compare.result.to }}
        />
      {/if}
    {:else if repoStore.activeRepo?.compare && repoStore.selectedCommit}
      <button
        data-compare-back
        onclick={backToCompare}
        class="flex w-full items-center gap-1.5 border-b border-border px-3 py-1.5 text-left text-xs text-accent hover:bg-bg-hover"
      >
        <ArrowLeft size={12} class="shrink-0" />
        <span class="shrink-0">{i18n.t.compareBack}</span>
        <span class="min-w-0 truncate font-mono text-text-muted">
          {repoStore.activeRepo.compare.fromLabel} ⇄ {repoStore.activeRepo.compare.toLabel}
        </span>
      </button>
    {/if}
    {#if repoStore.selectedCommit}
      <CommitDetail commit={repoStore.selectedCommit} />
    {/if}

    {#if repoStore.diff && !comparing && !stashing}
      <FileList files={repoStore.diff.files} stats={repoStore.diff.stats} />
      <DiffView
        files={repoStore.diff.files}
        context={repoStore.activeRepo?.diffContext ?? null}
        source={repoStore.activeRepo?.selectedCommit
          ? { kind: "commit", commit: repoStore.activeRepo.selectedCommit.oid }
          : repoStore.activeRepo?.diffContext
            ? { kind: repoStore.activeRepo.diffContext.kind }
            : null}
      />
    {/if}
    {/if}
  </div>
  {/if}
</aside>
