import { invoke } from "@tauri-apps/api/core";
import type { Author, RebaseProgress, MergeForecast, PendingFixup, FixupInfo, StaleBranch, DeletedBranch,
  ChangeKind,
  CompareResult,
  PatchInfo,
  StashEntry,
  BlockProposal,
  ReviewFinding,
  ConflictFile,
  RebaseCommit,
  RebaseStep,
  RepoOperation,
  HunkAction,
  CommitGraph,
  DiffResult,
  PullResult,
  PushStatus,
  RefLabel,
  RepoStatus,
  NetworkCall,
  PullMode,
  RemoteInfo,
  UndoState,
  UndoStep,
  FileCommit,
  BlameResult,
  ForgeRepo,
  CiStatus,
  PrDetail,
  ReviewEvent,
  Issue,
  PullRequest,
  NewPullRequest,
  GraphFilter,
  Identity,
  Profile,
  SignatureInfo,
  Worktree,
  Submodule,
  LfsStatus,
  LfsAction,
  BisectState,
  BisectTerm,
  ReflogEntry, RepoSummary, FlowConfig, FlowState, FlowKind, FlowFinishResult,
  SshKey,
  NewSshKey,
  SshTest,
  TrackerAccount,
  TrackerIssue,
} from "$lib/types";

/** Arguments every network command takes besides its own. */
function net(call: NetworkCall): { opId: string | null; credentials: NetworkCall["credentials"] } {
  return { opId: call.opId ?? null, credentials: call.credentials ?? null };
}

export async function openRepo(path: string): Promise<RepoStatus> {
  return invoke<RepoStatus>("open_repo", { path });
}

export async function cloneRepo(url: string, dest: string, call: NetworkCall = {}): Promise<RepoStatus> {
  return invoke<RepoStatus>("clone_repo", { url, dest, ...net(call) });
}

/** A new repository at `path` (made if missing), opened. */
export async function initRepo(
  path: string,
  branch: string,
  readme: boolean,
): Promise<{ status: RepoStatus; warning: string | null }> {
  return invoke("init_repo", { path, branch, readme });
}

/** Add `pattern` to `.gitignore`; stop tracking `untrack`. Whether the line was new. */
export async function ignorePaths(repoPath: string, pattern: string, untrack: string[] = []): Promise<boolean> {
  return invoke<boolean>("ignore_paths", { repoPath, pattern, untrack });
}

export async function closeRepo(path: string): Promise<string | null> {
  return invoke<string | null>("close_repo", { path });
}

export async function switchRepo(path: string): Promise<void> {
  return invoke("switch_repo", { path });
}

export async function getOpenRepos(): Promise<string[]> {
  return invoke<string[]>("get_open_repos");
}

export async function getCommitGraph(
  repoPath: string,
  skip: number,
  limit: number,
  filter?: GraphFilter | null,
): Promise<CommitGraph> {
  return invoke<CommitGraph>("get_commit_graph", { repoPath, skip, limit, filter: filter ?? null });
}

/** Graph rows matching a query (message, author, SHA, or `path:<pathspec>`),
 *  numbered as `filter` lays the graph out. */
/** The first `rows` rows, or null when the graph is still `knownVersion`. */
export async function refreshCommitGraph(
  repoPath: string,
  rows: number,
  filter: GraphFilter | null,
  knownVersion: number | null,
): Promise<CommitGraph | null> {
  return invoke<CommitGraph | null>("refresh_commit_graph", { repoPath, rows, filter, knownVersion });
}

export async function searchCommits(repoPath: string, query: string, filter?: GraphFilter | null): Promise<number[]> {
  return invoke<number[]>("search_commits", { repoPath, query, filter: filter ?? null });
}

/** Compare two branches, tags or commits. */
export async function compareRefs(
  repoPath: string,
  from: string,
  to: string,
  sinceBase: boolean,
  ignoreWhitespace = false,
): Promise<CompareResult> {
  return invoke<CompareResult>("compare_refs", { repoPath, from, to, sinceBase, ignoreWhitespace });
}

export async function getDiff(
  repoPath: string,
  fromHash?: string,
  toHash?: string,
  ignoreWhitespace = false,
): Promise<DiffResult> {
  return invoke<DiffResult>("get_diff", { repoPath, fromHash, toHash, ignoreWhitespace });
}

/** Diff of one working-copy file; `oldPath` is the source of a rename. */
export async function getFileDiff(
  repoPath: string,
  path: string,
  kind: ChangeKind,
  oldPath: string | null = null,
  ignoreWhitespace = false,
): Promise<DiffResult> {
  return invoke<DiffResult>("get_file_diff", { repoPath, path, oldPath, kind, ignoreWhitespace });
}

/** Stage/unstage/discard a hunk, or only `lines` (indices into the hunk). */
export async function applyHunkSelection(
  repoPath: string,
  path: string,
  hunkHeader: string,
  action: HunkAction,
  lines: number[] | null = null,
): Promise<void> {
  return invoke("apply_hunk_selection", { repoPath, path, hunkHeader, lines, action });
}

export async function getStagedDiff(repoPath: string): Promise<DiffResult> {
  return invoke<DiffResult>("get_staged_diff", { repoPath });
}

export async function getBranches(repoPath: string): Promise<RefLabel[]> {
  return invoke<RefLabel[]>("get_branches", { repoPath });
}

export async function getStatus(repoPath: string): Promise<RepoStatus> {
  return invoke<RepoStatus>("get_status", { repoPath });
}

export async function gitAction(
  repoPath: string,
  action: string,
  args: Record<string, unknown>,
): Promise<unknown> {
  return invoke("git_action", { repoPath, action, args });
}

export async function checkPushStatus(repoPath: string): Promise<PushStatus> {
  return invoke<PushStatus>("check_push_status", { repoPath });
}

/** Fetch one remote, or every remote when `remote` is null. */
export async function fetchRepo(repoPath: string, remote: string | null = null, call: NetworkCall = {}): Promise<void> {
  return invoke("fetch_repo", { repoPath, remote, ...net(call) });
}

export async function pullRepo(repoPath: string, mode: PullMode, call: NetworkCall = {}): Promise<PullResult> {
  return invoke<PullResult>("pull_repo", { repoPath, mode, ...net(call) });
}

export async function cancelNetworkOp(opId: string): Promise<boolean> {
  return invoke<boolean>("cancel_network_op", { opId });
}

export async function listRemotes(repoPath: string): Promise<RemoteInfo[]> {
  return invoke<RemoteInfo[]>("list_remotes", { repoPath });
}

export async function addRemote(repoPath: string, name: string, url: string): Promise<void> {
  return invoke("add_remote", { repoPath, name, url });
}

export async function removeRemote(repoPath: string, name: string): Promise<void> {
  return invoke("remove_remote", { repoPath, name });
}

export async function renameRemote(repoPath: string, oldName: string, newName: string): Promise<void> {
  return invoke("rename_remote", { repoPath, oldName, newName });
}

export async function setRemoteUrl(repoPath: string, name: string, fetchUrl: string, pushUrl: string | null): Promise<void> {
  return invoke("set_remote_url", { repoPath, name, fetchUrl, pushUrl });
}

export async function getRepoState(repoPath: string): Promise<RepoOperation> {
  return invoke<RepoOperation>("get_repo_state", { repoPath });
}

// ─── Operations in progress, rebase, conflicts ───

/** Local branches merged into `base`, or whose upstream is gone. */
export async function staleBranches(repoPath: string, base: string): Promise<StaleBranch[]> {
  return invoke<StaleBranch[]>("stale_branches", { repoPath, base });
}

export async function deleteBranches(repoPath: string, branches: DeletedBranch[]): Promise<DeletedBranch[]> {
  return invoke<DeletedBranch[]>("delete_branches", { repoPath, branches });
}

export async function restoreBranches(repoPath: string, branches: DeletedBranch[]): Promise<void> {
  return invoke("restore_branches", { repoPath, branches });
}

// ─── Git Flow ───

export async function flowState(repoPath: string): Promise<FlowState> {
  return invoke<FlowState>("flow_state", { repoPath });
}

export async function flowInit(repoPath: string, config: FlowConfig): Promise<void> {
  return invoke("flow_init", { repoPath, config });
}

/** Start a branch of `kind`; returns its full name. */
export async function flowStart(repoPath: string, kind: FlowKind, name: string): Promise<string> {
  return invoke<string>("flow_start", { repoPath, kind, name });
}

export async function flowFinish(repoPath: string, branch: string, tagMessage: string | null, keep: boolean): Promise<FlowFinishResult> {
  return invoke<FlowFinishResult>("flow_finish", { repoPath, branch, tagMessage, keep });
}

/** Whether merging `theirs` into `ours` would conflict (null: can't tell). */
export async function mergeForecast(repoPath: string, ours: string, theirs: string): Promise<MergeForecast | null> {
  return invoke<MergeForecast | null>("merge_forecast", { repoPath, ours, theirs });
}

/** Everyone who wrote or co-wrote a commit, most frequent first. */
export async function repoAuthors(repoPath: string): Promise<Author[]> {
  return invoke<Author[]>("repo_authors", { repoPath });
}

export async function fixupInfo(repoPath: string, target: string): Promise<FixupInfo> {
  return invoke<FixupInfo>("fixup_info", { repoPath, target });
}

/** Commit the staged changes as a fixup of `target`; with `apply`, fold it in now. */
export async function fixupCommit(repoPath: string, target: string, apply: boolean): Promise<PullResult> {
  return invoke<PullResult>("fixup_commit", { repoPath, target, apply });
}

export async function pendingFixups(repoPath: string): Promise<PendingFixup[]> {
  return invoke<PendingFixup[]>("pending_fixups", { repoPath });
}

/** Fold every pending fixup into its commit (autosquash rebase). */
export async function applyFixups(repoPath: string): Promise<PullResult> {
  return invoke<PullResult>("apply_fixups", { repoPath });
}

export async function rebaseProgress(repoPath: string): Promise<RebaseProgress | null> {
  return invoke<RebaseProgress | null>("rebase_progress", { repoPath });
}

export async function continueOperation(repoPath: string): Promise<PullResult> {
  return invoke<PullResult>("continue_operation", { repoPath });
}

export async function skipOperation(repoPath: string): Promise<PullResult> {
  return invoke<PullResult>("skip_operation", { repoPath });
}

export async function abortOperation(repoPath: string): Promise<void> {
  return invoke("abort_operation", { repoPath });
}

export async function rebaseOnto(repoPath: string, upstream: string): Promise<PullResult> {
  return invoke<PullResult>("rebase_onto", { repoPath, upstream });
}

export async function getRebasePlan(repoPath: string, base: string): Promise<RebaseCommit[]> {
  return invoke<RebaseCommit[]>("get_rebase_plan", { repoPath, base });
}

export async function interactiveRebase(repoPath: string, base: string, steps: RebaseStep[]): Promise<PullResult> {
  return invoke<PullResult>("interactive_rebase", { repoPath, base, steps });
}

export async function getConflict(repoPath: string, path: string): Promise<ConflictFile> {
  return invoke<ConflictFile>("get_conflict", { repoPath, path });
}

export async function saveConflictResolution(repoPath: string, path: string, content: string): Promise<void> {
  return invoke("save_conflict_resolution", { repoPath, path, content });
}

export async function resolveConflictWith(repoPath: string, path: string, side: "ours" | "theirs"): Promise<void> {
  return invoke("resolve_conflict_with", { repoPath, path, side });
}

export async function markConflictResolved(repoPath: string, path: string): Promise<void> {
  return invoke("mark_conflict_resolved", { repoPath, path });
}

export async function abortMerge(repoPath: string): Promise<void> {
  return invoke("abort_merge", { repoPath });
}

// ─── v0.2.0: Branch/Tag CRUD, Reset, Amend, Stash, Merge, Cherry-pick, Revert ───

export async function deleteBranch(repoPath: string, name: string, force: boolean): Promise<void> {
  return invoke("delete_branch", { repoPath, name, force });
}

export async function renameBranch(repoPath: string, oldName: string, newName: string): Promise<void> {
  return invoke("rename_branch", { repoPath, oldName, newName });
}

export async function deleteRemoteBranch(repoPath: string, remote: string, branch: string, call: NetworkCall = {}): Promise<void> {
  return invoke("delete_remote_branch", { repoPath, remote, branch, ...net(call) });
}

export async function createTag(
  repoPath: string,
  name: string,
  commit: string,
  message?: string,
  sign?: boolean,
): Promise<void> {
  return invoke("create_tag", { repoPath, name, commit, message: message ?? null, sign: sign ?? null });
}

export async function deleteTag(repoPath: string, name: string): Promise<void> {
  return invoke("delete_tag", { repoPath, name });
}

export async function deleteRemoteTag(repoPath: string, remote: string, tag: string, call: NetworkCall = {}): Promise<void> {
  return invoke("delete_remote_tag", { repoPath, remote, tag, ...net(call) });
}

/** `sign`: true / false forces signing on / off; undefined follows git config. */
export async function amendCommit(repoPath: string, message: string, sign?: boolean, noVerify = false): Promise<string> {
  return invoke<string>("amend_commit", { repoPath, message, sign: sign ?? null, noVerify });
}

export async function resetToCommit(repoPath: string, commit: string, mode: string): Promise<void> {
  return invoke("reset_to_commit", { repoPath, commit, mode });
}

export async function stashList(repoPath: string): Promise<StashEntry[]> {
  return invoke<StashEntry[]>("stash_list", { repoPath });
}

/** Save changes in a new stash: every change, or only `paths`. */
export async function stashSave(
  repoPath: string,
  message: string | null,
  includeUntracked: boolean,
  paths: string[] = [],
): Promise<void> {
  return invoke("stash_save", { repoPath, message, includeUntracked, paths });
}

/** What a stash holds (tracked changes, then untracked files as added). */
export async function stashShow(repoPath: string, stash: StashEntry, ignoreWhitespace = false): Promise<DiffResult> {
  return invoke<DiffResult>("stash_show", { repoPath, index: stash.index, oid: stash.oid, ignoreWhitespace });
}

export async function stashAction(repoPath: string, action: "apply" | "pop" | "drop", stash: StashEntry): Promise<void> {
  return invoke("stash_action", { repoPath, action, index: stash.index, oid: stash.oid });
}

/** A new branch where the stash was made, with the stash applied (and dropped). */
export async function stashBranch(repoPath: string, stash: StashEntry, name: string): Promise<void> {
  return invoke("stash_branch", { repoPath, index: stash.index, oid: stash.oid, name });
}

export async function mergeBranch(repoPath: string, branch: string): Promise<PullResult> {
  return invoke<PullResult>("merge_branch", { repoPath, branch });
}

/** Cherry-pick commits, applied in the order given (oldest first). */
export async function cherryPick(repoPath: string, commits: string[]): Promise<PullResult> {
  return invoke<PullResult>("cherry_pick", { repoPath, commits });
}

/** Revert commits, in the order given (newest first). */
export async function revertCommit(repoPath: string, commits: string[]): Promise<PullResult> {
  return invoke<PullResult>("revert_commit", { repoPath, commits });
}

/** Move a local branch forward to `to`; refused unless it is a fast-forward. */
export async function fastForward(repoPath: string, branch: string, to: string): Promise<void> {
  await gitAction(repoPath, "fast_forward", { branch, to });
}

export async function pushBranch(
  repoPath: string,
  remote: string,
  branch: string,
  setUpstream: boolean,
  force = false,
  call: NetworkCall = {},
): Promise<void> {
  return invoke("push_branch", { repoPath, remote, branch, setUpstream, force, ...net(call) });
}

export async function watchRepo(repoPath: string): Promise<void> {
  return invoke("watch_repo", { repoPath });
}

// ─── Git global config ───

export async function getGitConfig(): Promise<{ name: string; email: string }> {
  return invoke<{ name: string; email: string }>("get_git_config");
}

export async function setGitConfig(name: string, email: string): Promise<void> {
  return invoke("set_git_config", { name, email });
}

// ─── Undo / redo ───

export async function getUndoState(repoPath: string): Promise<UndoState> {
  return invoke<UndoState>("get_undo_state", { repoPath });
}

/** Run an undo or redo step; returns the step that reverses it. */
export async function applyUndoStep(repoPath: string, step: UndoStep): Promise<UndoStep> {
  return invoke<UndoStep>("apply_undo_step", { repoPath, step });
}

// ─── File history and blame ───

export async function getFileHistory(repoPath: string, path: string, limit?: number): Promise<FileCommit[]> {
  return invoke<FileCommit[]>("get_file_history", { repoPath, path, limit: limit ?? null });
}

export async function blameFile(repoPath: string, path: string, rev: string | null): Promise<BlameResult> {
  return invoke<BlameResult>("blame_file", { repoPath, path, rev });
}

export async function getCommitFileDiff(
  repoPath: string,
  commit: string,
  path: string,
  oldPath: string | null,
  ignoreWhitespace = false,
): Promise<DiffResult> {
  return invoke<DiffResult>("get_commit_file_diff", { repoPath, commit, path, oldPath, ignoreWhitespace });
}

// ─── Hosting services: GitHub, GitLab, Bitbucket ───

const creds = (call: NetworkCall) => call.credentials ?? null;

export async function forgeRepo(repoPath: string): Promise<ForgeRepo | null> {
  return invoke<ForgeRepo | null>("forge_repo", { repoPath });
}

export async function forgePullRequests(repoPath: string, call: NetworkCall = {}): Promise<PullRequest[]> {
  return invoke<PullRequest[]>("forge_pull_requests", { repoPath, credentials: creds(call) });
}

export async function forgeDefaultBranch(repoPath: string, call: NetworkCall = {}): Promise<string> {
  return invoke<string>("forge_default_branch", { repoPath, credentials: creds(call) });
}

export async function forgeCreatePullRequest(
  repoPath: string,
  pullRequest: NewPullRequest,
  call: NetworkCall = {},
): Promise<PullRequest> {
  return invoke<PullRequest>("forge_create_pull_request", { repoPath, pullRequest, credentials: creds(call) });
}

/** CI status per commit (at most 30 commits per call). */
export async function forgeCiStatuses(
  repoPath: string,
  shas: string[],
  call: NetworkCall = {},
): Promise<Record<string, CiStatus>> {
  return invoke<Record<string, CiStatus>>("forge_ci_statuses", { repoPath, shas, credentials: creds(call) });
}

export async function forgePullRequestDetail(repoPath: string, number: number, call: NetworkCall = {}): Promise<PrDetail> {
  return invoke<PrDetail>("forge_pull_request_detail", { repoPath, number, credentials: creds(call) });
}

export async function forgeSubmitReview(
  repoPath: string,
  number: number,
  event: ReviewEvent,
  body: string,
  call: NetworkCall = {},
): Promise<void> {
  return invoke("forge_submit_review", { repoPath, number, event, body, credentials: creds(call) });
}

export async function forgeAddComment(repoPath: string, number: number, body: string, call: NetworkCall = {}): Promise<void> {
  return invoke("forge_add_comment", { repoPath, number, body, credentials: creds(call) });
}

/** The signed-in user's login on the repository's hosting service. */
export async function forgeViewer(repoPath: string, call: NetworkCall = {}): Promise<string> {
  return invoke<string>("forge_viewer", { repoPath, credentials: creds(call) });
}

/** The SSH keys in ~/.ssh. */
export async function sshKeys(): Promise<SshKey[]> {
  return invoke<SshKey[]>("ssh_keys_list");
}

export async function sshKeyGenerate(key: NewSshKey): Promise<SshKey> {
  return invoke<SshKey>("ssh_key_generate", { key });
}

/** Try a key against a service (`ssh -T git@host`). */
export async function sshKeyTest(host: string, path: string): Promise<SshTest> {
  return invoke<SshTest>("ssh_key_test", { host, path });
}

/** Add a public key to the signed-in account on a service. */
export async function sshKeyUpload(host: string, title: string, publicKey: string, call: NetworkCall = {}): Promise<void> {
  return invoke("ssh_key_upload", { host, title, publicKey, credentials: creds(call) });
}

/** Check a tracker token and keep it in the keychain; returns the account as stored and the user's name. */
export async function trackerConnect(account: TrackerAccount, token: string): Promise<{ account: TrackerAccount; name: string }> {
  return invoke("tracker_connect", { account, token });
}

export async function trackerDisconnect(account: TrackerAccount): Promise<void> {
  return invoke("tracker_disconnect", { account });
}

/** Open issues assigned to the user on a connected tracker. */
export async function trackerIssues(account: TrackerAccount): Promise<TrackerIssue[]> {
  return invoke<TrackerIssue[]>("tracker_issues", { account });
}

/** Branch, sync and changes of any repository (open or not). */
export async function repoSummary(repoPath: string): Promise<RepoSummary> {
  return invoke<RepoSummary>("repo_summary", { repoPath });
}

export async function forgeIssues(repoPath: string, call: NetworkCall = {}): Promise<Issue[]> {
  return invoke<Issue[]>("forge_issues", { repoPath, credentials: creds(call) });
}

export async function checkoutPullRequest(repoPath: string, pr: PullRequest, call: NetworkCall = {}): Promise<string> {
  return invoke<string>("checkout_pull_request", { repoPath, pullRequest: pr, ...net(call) });
}

// ─── Identity & signing ───

/** Identity for a repository, or the global one when `repoPath` is null. */
export async function getIdentity(repoPath: string | null): Promise<Identity> {
  return invoke<Identity>("get_identity", { repoPath });
}

/** Writes a profile to the repository's config, or globally when `repoPath` is null. */
export async function applyProfile(repoPath: string | null, profile: Profile): Promise<void> {
  return invoke("apply_profile", { repoPath, profile });
}

/** Removes the repository's own identity / signing settings. */
export async function clearProfile(repoPath: string): Promise<void> {
  return invoke("clear_profile", { repoPath });
}

export async function verifyCommit(repoPath: string, oid: string): Promise<SignatureInfo> {
  return invoke<SignatureInfo>("verify_commit", { repoPath, oid });
}

// ─── Worktrees ───

export async function listWorktrees(repoPath: string): Promise<Worktree[]> {
  return invoke<Worktree[]>("list_worktrees", { repoPath });
}

/** With `newBranch`, creates it at `start` (HEAD if empty); otherwise checks out `start`. */
export async function addWorktree(
  repoPath: string,
  worktreePath: string,
  newBranch: string | null,
  start: string | null,
): Promise<void> {
  return invoke("add_worktree", { repoPath, worktreePath, newBranch, start });
}

export async function removeWorktree(repoPath: string, worktreePath: string, force: boolean): Promise<void> {
  return invoke("remove_worktree", { repoPath, worktreePath, force });
}

export async function pruneWorktrees(repoPath: string): Promise<void> {
  return invoke("prune_worktrees", { repoPath });
}

export async function lockWorktree(repoPath: string, worktreePath: string, locked: boolean): Promise<void> {
  return invoke("lock_worktree", { repoPath, worktreePath, locked });
}

// ─── Submodules ───

export async function listSubmodules(repoPath: string): Promise<Submodule[]> {
  return invoke<Submodule[]>("list_submodules", { repoPath });
}

/** Init + update (recursive); all submodules when `paths` is empty. */
export async function updateSubmodules(repoPath: string, paths: string[] = []): Promise<void> {
  return invoke("update_submodules", { repoPath, paths });
}

export async function syncSubmodules(repoPath: string): Promise<void> {
  return invoke("sync_submodules", { repoPath });
}

export async function addSubmodule(repoPath: string, url: string, subPath: string, branch: string | null): Promise<void> {
  return invoke("add_submodule", { repoPath, url, subPath, branch });
}

export async function removeSubmodule(repoPath: string, subPath: string): Promise<void> {
  return invoke("remove_submodule", { repoPath, subPath });
}

// ─── Git LFS ───

export async function lfsStatus(repoPath: string): Promise<LfsStatus> {
  return invoke<LfsStatus>("lfs_status", { repoPath });
}

export async function lfsAction(repoPath: string, action: LfsAction, pattern?: string): Promise<void> {
  return invoke("lfs_action", { repoPath, action, pattern: pattern ?? null });
}

// ─── Bisect ───

export async function bisectState(repoPath: string): Promise<BisectState> {
  return invoke<BisectState>("bisect_state", { repoPath });
}

/** `bad` defaults to HEAD. */
export async function bisectStart(repoPath: string, bad: string | null, good: string[]): Promise<BisectState> {
  return invoke<BisectState>("bisect_start", { repoPath, bad, good });
}

/** Marks `rev`, or the commit checked out when omitted. */
export async function bisectMark(repoPath: string, term: BisectTerm, rev?: string): Promise<BisectState> {
  return invoke<BisectState>("bisect_mark", { repoPath, term, rev: rev ?? null });
}

export async function bisectReset(repoPath: string): Promise<void> {
  return invoke("bisect_reset", { repoPath });
}

// ─── Reflog ───

export async function getReflog(repoPath: string, refname?: string, limit?: number): Promise<ReflogEntry[]> {
  return invoke<ReflogEntry[]>("get_reflog", { repoPath, refname: refname ?? null, limit: limit ?? null });
}

// ─── Image diff, external tools, terminal ───

/** A file's bytes as base64: working tree (`rev` null), index (""), or a commit. Null if absent. */
export async function readFileBytes(repoPath: string, rev: string | null, path: string): Promise<string | null> {
  return invoke<string | null>("read_file_bytes", { repoPath, rev, path });
}

export type DiffToolTarget =
  | { kind: "commit"; commit: string }
  | { kind: "compare"; from: string; to: string }
  | { kind: "staged" }
  | { kind: "unstaged" };

/** Open one file's change in the external diff tool (`tool` "" = git config). */
export async function openDifftool(
  repoPath: string,
  target: DiffToolTarget,
  path: string,
  oldPath: string | null,
  tool: string,
): Promise<void> {
  return invoke("open_difftool", { repoPath, target, path, oldPath, tool: tool || null });
}

/** Resolve a conflicted file in the external merge tool; true once resolved. */
export async function runMergetool(repoPath: string, path: string, tool: string): Promise<boolean> {
  return invoke<boolean>("run_mergetool", { repoPath, path, tool: tool || null });
}

export async function openInEditor(repoPath: string, path: string, editor: string): Promise<void> {
  return invoke("open_in_editor", { repoPath, path, editor: editor || null });
}

/** Show a file ("" for the repository) in the system's file manager. */
export async function revealPath(repoPath: string, path: string): Promise<void> {
  return invoke("reveal_path", { repoPath, path });
}

export async function openExternalTerminal(path: string, app: string): Promise<void> {
  return invoke("open_external_terminal", { path, app: app || null });
}

export async function terminalOpen(cwd: string, cols: number, rows: number, shell: string): Promise<number> {
  return invoke<number>("terminal_open", { cwd, cols, rows, shell: shell || null });
}

export async function terminalWrite(id: number, data: string): Promise<void> {
  return invoke("terminal_write", { id, data });
}

export async function terminalResize(id: number, cols: number, rows: number): Promise<void> {
  return invoke("terminal_resize", { id, cols, rows });
}

export async function terminalClose(id: number): Promise<void> {
  return invoke("terminal_close", { id });
}

// ─── AI ───

export type CliKind = "claude" | "codex" | "antigravity";

/** Where a request goes (see the backend's `ai::Provider`). */
export type ProviderSpec =
  | { kind: "anthropic"; model: string }
  | { kind: "cli"; cli: CliKind; model: string | null; path: string | null }
  | { kind: "openai"; id: string; baseUrl: string; model: string };

/** Where an API key is kept: the API's URL and our own user name. */
export interface KeySlot {
  url: string;
  user: string;
}

export interface KeyStatus {
  configured: boolean;
  /** "store" (git credential store / keychain) or "env" (ANTHROPIC_API_KEY). */
  source: "store" | "env" | null;
}

export interface CliInfo {
  cli: CliKind;
  path: string | null;
  version: string | null;
}

export async function aiKeyStatus(slot: KeySlot): Promise<KeyStatus> {
  return invoke<KeyStatus>("ai_key_status", { slot });
}

export async function aiSetKey(slot: KeySlot, key: string): Promise<void> {
  return invoke("ai_set_key", { slot, key });
}

export async function aiClearKey(slot: KeySlot): Promise<void> {
  return invoke("ai_clear_key", { slot });
}

/** Installed assistant CLIs; `paths` are custom locations by binary name. */
export async function aiDetectClis(paths: Record<string, string>): Promise<CliInfo[]> {
  return invoke<CliInfo[]>("ai_detect_clis", { paths });
}

export async function aiListModels(id: string, baseUrl: string): Promise<string[]> {
  return invoke<string[]>("ai_list_models", { id, baseUrl });
}

/** Text also streams as "ai-delta" events `{id, text}` for `requestId`. */
export async function aiCommitMessage(
  repoPath: string,
  requestId: string,
  provider: ProviderSpec,
  hint: string | null,
  paths: string[] | null = null,
  language: string | null = null,
  allowLarge = false,
): Promise<string> {
  return invoke<string>("ai_commit_message", { repoPath, requestId, provider, hint, paths, language, allowLarge });
}

export async function aiExplainCommit(
  repoPath: string,
  oid: string,
  requestId: string,
  provider: ProviderSpec,
  locale: string,
  allowLarge = false,
): Promise<string> {
  return invoke<string>("ai_explain_commit", { repoPath, oid, requestId, provider, locale, allowLarge });
}

export async function aiSquashMessage(
  repoPath: string,
  requestId: string,
  provider: ProviderSpec,
  oids: string[],
  language: string | null,
  allowLarge = false,
): Promise<string> {
  return invoke<string>("ai_squash_message", { repoPath, requestId, provider, oids, language, allowLarge });
}

export async function aiReviewChanges(
  repoPath: string,
  requestId: string,
  provider: ProviderSpec,
  paths: string[] | null,
  locale: string,
  allowLarge = false,
): Promise<ReviewFinding[]> {
  return invoke<ReviewFinding[]>("ai_review_changes", { repoPath, requestId, provider, paths, locale, allowLarge });
}

export async function aiPullRequest(
  repoPath: string,
  remote: string,
  base: string,
  requestId: string,
  provider: ProviderSpec,
  hint: string | null,
  language: string | null,
  allowLarge = false,
): Promise<string> {
  return invoke<string>("ai_pull_request", { repoPath, remote, base, requestId, provider, hint, language, allowLarge });
}

export async function aiResolveConflict(
  repoPath: string,
  path: string,
  blocks: number[],
  requestId: string,
  provider: ProviderSpec,
  locale: string,
  allowLarge = false,
): Promise<BlockProposal[]> {
  return invoke<BlockProposal[]>("ai_resolve_conflict", { repoPath, path, blocks, requestId, provider, locale, allowLarge });
}

export async function aiTest(requestId: string, provider: ProviderSpec): Promise<string> {
  return invoke<string>("ai_test", { requestId, provider });
}

export async function aiCancel(requestId: string): Promise<void> {
  return invoke("ai_cancel", { requestId });
}

// ─── Patch files ───

/** The commits as one patch, in the order given (oldest first). */
export async function formatPatches(repoPath: string, oids: string[]): Promise<string> {
  return invoke<string>("format_patches", { repoPath, oids });
}

export async function savePatches(repoPath: string, oids: string[], dest: string): Promise<void> {
  return invoke("save_patches", { repoPath, oids, dest });
}

/** A patch from a file (`path`) or pasted (`text`). */
export type PatchSource = { path: string } | { text: string };

export async function inspectPatch(repoPath: string, source: PatchSource): Promise<PatchInfo> {
  return invoke<PatchInfo>("inspect_patch", { repoPath, ...source });
}

export async function applyPatch(repoPath: string, source: PatchSource, asCommits: boolean): Promise<void> {
  return invoke("apply_patch", { repoPath, ...source, asCommits });
}

// ─── In-app editor ───

export async function readWorkFile(repoPath: string, path: string): Promise<import("$lib/types").WorkFile> {
  return invoke("read_work_file", { repoPath, path });
}

/** Save; with `expected`, fails with `changed-on-disk` if the file changed since it was read. Returns the new stamp. */
export async function writeWorkFile(repoPath: string, path: string, content: string, expected: string | null): Promise<string> {
  return invoke<string>("write_work_file", { repoPath, path, content, expected });
}

export async function listWorkFiles(repoPath: string): Promise<string[]> {
  return invoke<string[]>("list_work_files", { repoPath });
}
