<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import { continueOperation, skipOperation, abortOperation } from "$lib/services/git";
  import { handleOperationResult, refreshRepo } from "$lib/services/repo-actions";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import { AlertTriangle, Play, SkipForward, X, CheckCircle2 } from "lucide-svelte";

  let busy = $state(false);
  let confirmAbort = $state(false);

  let repo = $derived(repoStore.activeRepo);
  let operation = $derived(repo?.operation ?? "normal");
  let conflicts = $derived(repo?.status?.conflicted.length ?? 0);
  let canSkip = $derived(operation === "rebase" || operation === "cherry-pick" || operation === "revert");

  let label = $derived(
    operation === "merge"
      ? i18n.t.opMerge
      : operation === "rebase"
        ? i18n.t.opRebase
        : operation === "cherry-pick"
          ? i18n.t.opCherryPick
          : i18n.t.opRevert,
  );

  async function run(step: "continue" | "skip") {
    if (!repo || busy) return;
    busy = true;
    try {
      const result =
        step === "continue" ? await continueOperation(repo.repoPath) : await skipOperation(repo.repoPath);
      await handleOperationResult(result, step === "continue" ? i18n.t.operationCompleted : i18n.t.commitSkipped);
    } catch (e) {
      toastStore.error(String(e));
      await refreshRepo();
    } finally {
      busy = false;
    }
  }

  async function abort() {
    confirmAbort = false;
    if (!repo || busy) return;
    busy = true;
    try {
      await abortOperation(repo.repoPath);
      repo.conflictPath = null;
      await refreshRepo();
      toastStore.success(i18n.t.operationAborted);
    } catch (e) {
      toastStore.error(String(e));
    } finally {
      busy = false;
    }
  }
</script>

{#if operation !== "normal"}
  <div class="flex items-center gap-2 border-b border-yellow-400/30 bg-yellow-400/10 px-3 py-1.5 text-xs">
    {#if conflicts > 0}
      <AlertTriangle size={14} class="shrink-0 text-yellow-400" />
    {:else}
      <CheckCircle2 size={14} class="shrink-0 text-diff-add" />
    {/if}
    <span class="font-semibold text-yellow-300">{i18n.t.operationInProgress(label)}</span>
    <span class="truncate text-text-secondary">
      {conflicts > 0 ? i18n.t.conflictsLeft(conflicts) : i18n.t.readyToContinue}
    </span>
    <div class="flex-1"></div>
    <button
      onclick={() => run("continue")}
      disabled={busy || conflicts > 0}
      class="flex items-center gap-1 rounded bg-accent px-2 py-0.5 font-medium text-white hover:bg-accent-hover disabled:opacity-40"
    >
      <Play size={11} /> {i18n.t.continueOp}
    </button>
    {#if canSkip}
      <button
        onclick={() => run("skip")}
        disabled={busy}
        class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-text-primary disabled:opacity-40"
      >
        <SkipForward size={11} /> {i18n.t.skipOp}
      </button>
    {/if}
    <button
      onclick={() => (confirmAbort = true)}
      disabled={busy}
      class="flex items-center gap-1 rounded px-2 py-0.5 text-text-secondary hover:bg-bg-hover hover:text-diff-remove disabled:opacity-40"
    >
      <X size={11} /> {i18n.t.abortOp}
    </button>
  </div>
{/if}

{#if confirmAbort}
  <ConfirmDialog
    title={i18n.t.abortOp}
    message={i18n.t.operationInProgress(label) + " — " + i18n.t.abortOp + "?"}
    confirmLabel={i18n.t.abortOp}
    onconfirm={abort}
    oncancel={() => (confirmAbort = false)}
  />
{/if}
