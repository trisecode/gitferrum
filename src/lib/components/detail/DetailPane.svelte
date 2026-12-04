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
  import { X } from "lucide-svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
</script>

<aside class="flex flex-col overflow-hidden border-l border-border bg-bg-secondary">
  <div class="flex items-center justify-between border-b border-border px-3 py-1.5">
    <span class="text-xs font-semibold uppercase tracking-wider text-text-muted">
      {repoStore.activeRepo?.conflictPath
        ? i18n.t.resolveConflict
        : repoStore.activeRepo?.fileView
          ? repoStore.activeRepo.fileView.mode === "blame" ? i18n.t.blame : i18n.t.fileHistory
          : repoStore.activeRepo?.prView
            ? repoStore.activeRepo.forge?.kind === "gitlab" ? i18n.t.mergeRequests : i18n.t.pullRequests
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
      {#if view.mode === "blame"}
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
    {#if repoStore.selectedCommit}
      <CommitDetail commit={repoStore.selectedCommit} />
    {/if}

    {#if repoStore.diff}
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
