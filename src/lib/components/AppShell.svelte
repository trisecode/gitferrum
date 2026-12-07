<script lang="ts">
  import { repoStore } from "$lib/stores/repo.svelte";
  import { uiStore } from "$lib/stores/ui.svelte";
  import { i18n } from "$lib/stores/i18n.svelte";
  import { resetToCommit, deleteBranch, deleteRemoteBranch, gitAction, getStatus, rebaseOnto } from "$lib/services/git";
  import { executePush, refreshRepo, handleOperationResult, remoteUpdate, pullAction, undoAction, describeUndo, stashToBranch, openEditor } from "$lib/services/repo-actions";
  import { networkStore } from "$lib/stores/network.svelte";
  import { toastStore } from "$lib/stores/toast.svelte";
  import Sidebar from "./sidebar/Sidebar.svelte";
  import CenterPane from "./graph/CenterPane.svelte";
  import DetailPane from "./detail/DetailPane.svelte";
  import ChangesPanel from "./ChangesPanel.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TerminalPanel from "./TerminalPanel.svelte";
  import WelcomeScreen from "./WelcomeScreen.svelte";
  import CommitDialog from "./CommitDialog.svelte";
  import CloneDialog from "./CloneDialog.svelte";
  import InitDialog from "./InitDialog.svelte";
  import MergeForecast from "./MergeForecast.svelte";
  import CleanupBranchesDialog from "./CleanupBranchesDialog.svelte";
  import FlowDialog from "./FlowDialog.svelte";
  import Launchpad from "./Launchpad.svelte";
  import FixupDialog from "./FixupDialog.svelte";
  import HookFailureDialog from "./HookFailureDialog.svelte";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import SettingsDialog from "./SettingsDialog.svelte";
  import MergeConflictDialog from "./MergeConflictDialog.svelte";
  import CreateTagDialog from "./CreateTagDialog.svelte";
  import StashDialog from "./StashDialog.svelte";
  import ApplyPatchDialog from "./ApplyPatchDialog.svelte";
  import CreateBranchDialog from "./CreateBranchDialog.svelte";
  import BranchDropMenu from "./BranchDropMenu.svelte";
  import MergeDialog from "./MergeDialog.svelte";
  import RebaseDialog from "./RebaseDialog.svelte";
  import CredentialsDialog from "./CredentialsDialog.svelte";
  import RemotesDialog from "./RemotesDialog.svelte";
  import CreatePullRequestDialog from "./CreatePullRequestDialog.svelte";
  import AddWorktreeDialog from "./AddWorktreeDialog.svelte";
  import ReflogDialog from "./ReflogDialog.svelte";
  import InputDialog from "./InputDialog.svelte";
  import { addSubmodule } from "$lib/services/git";
  import { lfsActionWithToast } from "$lib/services/repo-tools";
  import { X } from "lucide-svelte";

  async function handleAddSubmodule(v: Record<string, string>): Promise<boolean> {
    const repo = repoStore.activeRepo;
    if (!repo) return false;
    try {
      await addSubmodule(repo.repoPath, v.url, v.path, v.branch || null);
      toastStore.success(i18n.t.submoduleAdded(v.path));
      await refreshRepo(repo);
      return true;
    } catch (e) {
      toastStore.error(String(e));
      return false;
    }
  }

  let rightPanelOpen = $derived(uiStore.detailPaneOpen || uiStore.changesPanelOpen);
  let gridColumns = $derived(
    `${uiStore.sidebarCollapsed ? 48 : 240}px 1fr ${rightPanelOpen ? uiStore.rightPanelWidth : 0}px`,
  );
  let resizing = $state(false);

  function startResize(e: PointerEvent) {
    e.preventDefault();
    resizing = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onResize(e: PointerEvent) {
    if (resizing) uiStore.setRightPanelWidth(window.innerWidth - e.clientX);
  }

  function stopResize(e: PointerEvent) {
    resizing = false;
    (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
  }

  /** Double-click: toggle between the default width and a wide diff view. */
  function toggleWide() {
    const wide = Math.round(window.innerWidth * 0.6);
    uiStore.setRightPanelWidth(uiStore.rightPanelWidth < wide - 40 ? wide : 320);
  }

  async function handlePushConfirm() {
    const confirm = uiStore.pushConfirm;
    if (!confirm) return;
    uiStore.pushConfirm = null;
    await executePush(confirm.remote, confirm.branch, true);
  }

  async function handleDeleteBranchConfirm() {
    const info = uiStore.deleteBranchConfirm;
    if (!info) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    uiStore.deleteBranchConfirm = null;
    try {
      await deleteBranch(repo.repoPath, info.name, info.force);
      await refreshRepo();
      toastStore.success(i18n.t.branchDeleted(info.name));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleDeleteRemoteBranchConfirm() {
    const info = uiStore.deleteRemoteBranchConfirm;
    if (!info) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    uiStore.deleteRemoteBranchConfirm = null;
    await remoteUpdate(
      (call) => deleteRemoteBranch(repo.repoPath, info.remote, info.branch, call),
      i18n.t.remoteBranchDeleted(info.fullName),
    );
  }

  async function handleForcePush() {
    const info = networkStore.pushRejected;
    networkStore.pushRejected = null;
    if (info) await executePush(info.remote, info.branch, info.setUpstream, true);
  }

  async function handlePullAfterReject() {
    networkStore.pushRejected = null;
    await pullAction();
  }

  async function handleResetHardConfirm() {
    const info = uiStore.resetConfirm;
    if (!info) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    uiStore.resetConfirm = null;
    try {
      await resetToCommit(repo.repoPath, info.commit, info.mode);
      await refreshRepo();
      toastStore.success(i18n.t.resetComplete(info.mode));
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleDiscardFileConfirm() {
    const info = uiStore.discardFileConfirm;
    if (!info) return;
    const repo = repoStore.activeRepo;
    if (!repo) return;
    uiStore.discardFileConfirm = null;
    try {
      await gitAction(repo.repoPath, "discard_files", {
        files: info.paths,
        untracked_files: info.untrackedPaths,
      });
      repo.status = await getStatus(repo.repoPath);
      toastStore.success(i18n.t.changesDiscarded);
    } catch (e) {
      toastStore.error(String(e));
    }
  }

  async function handleRebaseOntoConfirm() {
    const info = uiStore.rebaseOntoConfirm;
    const repo = repoStore.activeRepo;
    uiStore.rebaseOntoConfirm = null;
    if (!info || !repo) return;
    try {
      const result = await rebaseOnto(repo.repoPath, info.target);
      await handleOperationResult(result, i18n.t.rebaseCompleted);
    } catch (e) {
      toastStore.error(String(e));
      await refreshRepo();
    }
  }

  async function handleDiscardAllConfirm() {
    const repo = repoStore.activeRepo;
    if (!repo) return;
    uiStore.discardAllConfirm = false;
    try {
      await gitAction(repo.repoPath, "discard_all", {});
      repo.status = await getStatus(repo.repoPath);
      toastStore.success(i18n.t.allChangesDiscarded);
    } catch (e) {
      toastStore.error(String(e));
    }
  }
</script>

{#if !repoStore.isRepoOpen}
  <WelcomeScreen />
{:else}
  <div class="app-shell" class:no-transition={resizing} style:grid-template-columns={gridColumns}>
    <Sidebar />
    <div class="flex min-h-0 min-w-0 flex-col overflow-hidden">
      <CenterPane />
      {#if uiStore.terminalOpen}
        <TerminalPanel />
      {/if}
    </div>

    {#if uiStore.detailPaneOpen}
      <DetailPane />
    {:else if uiStore.changesPanelOpen}
      <ChangesPanel />
    {/if}

    <StatusBar />

    {#if rightPanelOpen}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="resize-handle"
        class:active={resizing}
        style:right="{uiStore.rightPanelWidth - 3}px"
        title={i18n.t.resizePanel}
        onpointerdown={startResize}
        onpointermove={onResize}
        onpointerup={stopResize}
        ondblclick={toggleWide}
      ></div>
    {/if}
  </div>

  {#if uiStore.commitDialogOpen}
    <CommitDialog />
  {/if}
{/if}

{#if uiStore.cloneDialogOpen}
  <CloneDialog />
{/if}

{#if uiStore.initDialogOpen}
  <InitDialog />
{/if}

{#if uiStore.cleanupBranchesOpen && repoStore.activeRepo}
  <CleanupBranchesDialog />
{/if}

{#if uiStore.launchpadOpen}
  <Launchpad />
{/if}

{#if uiStore.flowDialog && repoStore.activeRepo}
  {#key uiStore.flowDialog}
    <FlowDialog />
  {/key}
{/if}

{#if uiStore.fixupDialog && repoStore.activeRepo}
  <FixupDialog />
{/if}

{#if uiStore.newFileOpen && repoStore.activeRepo}
  <InputDialog
    title={i18n.t.newFileTitle}
    submitLabel={i18n.t.newFileCreate}
    fields={[{ id: "path", label: i18n.t.newFilePath, value: "", hint: i18n.t.newFileHint, required: true, mono: true }]}
    onsubmit={async (v) => {
      openEditor(v.path.replace(/^\/+/, ""));
      return true;
    }}
    oncancel={() => (uiStore.newFileOpen = false)}
  />
{/if}

{#if uiStore.hookFailure}
  <HookFailureDialog />
{/if}

{#if networkStore.credentialRequest}
  <CredentialsDialog />
{/if}

{#if uiStore.createPullRequestOpen}
  <CreatePullRequestDialog />
{/if}

{#if uiStore.undoPushedConfirm && repoStore.activeRepo?.undo}
  <ConfirmDialog
    title={i18n.t.undoPushedTitle}
    message={i18n.t.undoPushedMessage(describeUndo(repoStore.activeRepo.undo))}
    confirmLabel={i18n.t.undo}
    onconfirm={() => {
      uiStore.undoPushedConfirm = false;
      undoAction(true);
    }}
    oncancel={() => (uiStore.undoPushedConfirm = false)}
  />
{/if}

{#if uiStore.remotesDialogOpen}
  <RemotesDialog />
{/if}

{#if networkStore.pushRejected}
  {@const rejected = networkStore.pushRejected}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50"
    onkeydown={(e) => e.key === "Escape" && (networkStore.pushRejected = null)}
  >
    <div class="w-[460px] rounded-lg border border-border bg-bg-secondary shadow-2xl">
      <div class="flex items-center gap-2 border-b border-border px-4 py-3">
        <span class="flex-1 text-sm font-semibold text-text-primary">{i18n.t.pushRejectedTitle}</span>
        <button onclick={() => (networkStore.pushRejected = null)} class="rounded p-1 text-text-secondary hover:bg-bg-hover hover:text-text-primary">
          <X size={14} />
        </button>
      </div>
      <p class="p-4 text-xs text-text-secondary">{i18n.t.pushRejectedMessage(rejected.branch)}</p>
      <div class="flex items-center justify-end gap-2 border-t border-border px-4 py-2">
        <button onclick={() => (networkStore.pushRejected = null)} class="rounded px-3 py-1.5 text-sm text-text-secondary hover:bg-bg-hover">{i18n.t.cancel}</button>
        <button onclick={handleForcePush} class="rounded border border-diff-remove/50 px-3 py-1.5 text-sm text-diff-remove hover:bg-diff-remove-bg">{i18n.t.forcePush}</button>
        <button onclick={handlePullAfterReject} class="rounded bg-accent px-3 py-1.5 text-sm font-medium text-white hover:bg-accent-hover">{i18n.t.pull}</button>
      </div>
    </div>
  </div>
{/if}

{#if uiStore.pushConfirm}
  <ConfirmDialog
    title={i18n.t.pushNewBranchTitle}
    message={i18n.t.pushNewBranchMessage(uiStore.pushConfirm.branch, uiStore.pushConfirm.remote)}
    confirmLabel={i18n.t.pushNewBranchConfirm}
    onconfirm={handlePushConfirm}
    oncancel={() => (uiStore.pushConfirm = null)}
  />
{/if}

{#if uiStore.settingsOpen}
  <SettingsDialog />
{/if}

{#if uiStore.mergeConflict}
  <MergeConflictDialog />
{/if}

{#if uiStore.reflogOpen}
  <ReflogDialog />
{/if}
{#if uiStore.addWorktree}
  <AddWorktreeDialog />
{/if}
{#if uiStore.addSubmoduleOpen}
  <InputDialog
    title={i18n.t.addSubmodule}
    submitLabel={i18n.t.addSubmodule}
    fields={[
      { id: "url", label: i18n.t.submoduleUrl, placeholder: "https://github.com/org/lib.git", required: true, mono: true },
      { id: "path", label: i18n.t.submodulePath, placeholder: "vendor/lib", required: true, mono: true },
      { id: "branch", label: i18n.t.submoduleBranch, placeholder: "main" },
    ]}
    onsubmit={handleAddSubmodule}
    oncancel={() => (uiStore.addSubmoduleOpen = false)}
  />
{/if}
{#if uiStore.lfsTrackOpen}
  <InputDialog
    title={i18n.t.lfsTrackTitle}
    submitLabel={i18n.t.lfsTrackTitle}
    fields={[{ id: "pattern", label: i18n.t.lfsPattern, placeholder: "*.psd", hint: i18n.t.lfsPatternHint, required: true, mono: true }]}
    onsubmit={async (v) => { await lfsActionWithToast("track", v.pattern); return true; }}
    oncancel={() => (uiStore.lfsTrackOpen = false)}
  />
{/if}
{#if uiStore.confirmAction}
  {@const action = uiStore.confirmAction}
  <ConfirmDialog
    title={action.title}
    message={action.message}
    confirmLabel={action.confirmLabel}
    onconfirm={() => {
      // Read before clearing: `action` follows uiStore.confirmAction.
      const run = uiStore.confirmAction?.run;
      uiStore.confirmAction = null;
      run?.();
    }}
    oncancel={() => {
      const cancel = uiStore.confirmAction?.cancel;
      uiStore.confirmAction = null;
      cancel?.();
    }}
  />
{/if}

<BranchDropMenu />
{#if uiStore.createBranch}
  <CreateBranchDialog />
{/if}
{#if uiStore.createTag}
  <CreateTagDialog />
{/if}
{#if uiStore.stashDialog}
  <StashDialog />
{/if}
{#if uiStore.applyPatchOpen}
  <ApplyPatchDialog />
{/if}
{#if uiStore.stashBranchFor}
  {@const stash = uiStore.stashBranchFor}
  <InputDialog
    title={i18n.t.stashToBranch}
    submitLabel={i18n.t.createBranchTitle}
    fields={[{ id: "name", label: i18n.t.newBranchName, hint: i18n.t.stashToBranchHint, required: true, mono: true }]}
    onsubmit={async (v) => {
      const ok = await stashToBranch(stash, v.name);
      if (ok) uiStore.stashBranchFor = null;
      return ok;
    }}
    oncancel={() => (uiStore.stashBranchFor = null)}
  />
{/if}

{#if uiStore.resetConfirm}
  <ConfirmDialog
    title={i18n.t.resetHard}
    message={i18n.t.resetHardWarning}
    confirmLabel={i18n.t.confirm}
    onconfirm={handleResetHardConfirm}
    oncancel={() => (uiStore.resetConfirm = null)}
  />
{/if}

{#if uiStore.mergeDialogOpen}
  <MergeDialog />
{/if}

{#if uiStore.rebaseDialog}
  <RebaseDialog />
{/if}

{#if uiStore.rebaseOntoConfirm}
  <ConfirmDialog
    title={i18n.t.rebaseOntoTitle}
    message={i18n.t.rebaseOntoMessage(repoStore.currentBranch ?? "HEAD", uiStore.rebaseOntoConfirm.target)}
    confirmLabel={i18n.t.rebaseOntoTitle}
    onconfirm={handleRebaseOntoConfirm}
    oncancel={() => (uiStore.rebaseOntoConfirm = null)}
  >
    <MergeForecast ours={uiStore.rebaseOntoConfirm.target} theirs="HEAD" />
  </ConfirmDialog>
{/if}

{#if uiStore.deleteBranchConfirm}
  <ConfirmDialog
    title={uiStore.deleteBranchConfirm.force ? i18n.t.forceDeleteBranchTitle : i18n.t.deleteBranchTitle}
    message={uiStore.deleteBranchConfirm.force
      ? i18n.t.forceDeleteBranchConfirm(uiStore.deleteBranchConfirm.name)
      : i18n.t.deleteBranchConfirm(uiStore.deleteBranchConfirm.name)}
    confirmLabel={i18n.t.deleteConfirm}
    onconfirm={handleDeleteBranchConfirm}
    oncancel={() => (uiStore.deleteBranchConfirm = null)}
  />
{/if}

{#if uiStore.deleteRemoteBranchConfirm}
  <ConfirmDialog
    title={i18n.t.deleteRemoteBranch}
    message={i18n.t.deleteRemoteBranchConfirm(uiStore.deleteRemoteBranchConfirm.fullName)}
    confirmLabel={i18n.t.deleteConfirm}
    onconfirm={handleDeleteRemoteBranchConfirm}
    oncancel={() => (uiStore.deleteRemoteBranchConfirm = null)}
  />
{/if}

{#if uiStore.discardFileConfirm}
  <ConfirmDialog
    title={i18n.t.discardFileTitle}
    message={i18n.t.discardFileMessage}
    confirmLabel={i18n.t.discardChanges}
    onconfirm={handleDiscardFileConfirm}
    oncancel={() => (uiStore.discardFileConfirm = null)}
  />
{/if}

{#if uiStore.discardAllConfirm}
  <ConfirmDialog
    title={i18n.t.discardAllTitle}
    message={i18n.t.discardAllMessage}
    confirmLabel={i18n.t.discardAllChanges}
    onconfirm={handleDiscardAllConfirm}
    oncancel={() => (uiStore.discardAllConfirm = false)}
  />
{/if}

<style>
  .app-shell {
    position: relative;
    display: grid;
    grid-template-rows: 1fr auto;
    height: 100vh;
    overflow: hidden;
    transition: grid-template-columns 0.2s ease;
  }

  .app-shell.no-transition {
    transition: none;
    cursor: col-resize;
    user-select: none;
  }

  .resize-handle {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 6px;
    cursor: col-resize;
    z-index: 20;
  }

  .resize-handle:hover,
  .resize-handle.active {
    background: var(--color-accent);
    opacity: 0.5;
  }
</style>
