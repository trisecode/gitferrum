export interface CommitNode {
  oid: string;
  short_oid: string;
  /** First line of the commit message. */
  message: string;
  /** Rest of the commit message (may be empty). */
  body: string;
  author_name: string;
  author_email: string;
  author_timestamp: number;
  parents: string[];
  refs: RefLabel[];
  column: number;
  row: number;
  color_index: number;
  /** Outside the author / date filter: drawn faded. */
  dimmed: boolean;
  /** Carries a GPG / SSH / X.509 signature (not yet verified). */
  signed: boolean;
}

/** What the graph shows (see `GraphFilter` in graph.rs). */
export interface GraphFilter {
  /** Full ref names left out of the graph. */
  hidden: string[];
  /** When not empty, only these refs are shown. */
  solo: string[];
  /** Dim commits whose author does not contain this. */
  author: string | null;
  /** Dim commits not by the repository's user.email. */
  mine: boolean;
  /** Unix seconds; dim commits outside the range. */
  since: number | null;
  until: number | null;
}

export interface RefLabel {
  name: string;
  kind: RefKind;
  is_head: boolean;
}

export type RefKind = "localbranch" | "remotebranch" | "tag";

export interface CommitGraph {
  /** Layout identity: equal versions mean the same rows and labels. */
  version: number;
  nodes: CommitNode[];
  edges: GraphEdge[];
  total_count: number;
  /** Highest lane index used anywhere in the history. */
  max_column: number;
}

export interface GraphEdge {
  from_oid: string;
  to_oid: string;
  color_index: number;
  from_row: number;
  from_column: number;
  to_row: number;
  to_column: number;
  /** Column the line travels in between the two commits. */
  lane: number;
}

export interface DiffResult {
  files: FileDiff[];
  stats: DiffStats;
}

export interface FileDiff {
  path: string;
  status: FileStatus;
  hunks: DiffHunk[];
  is_binary: boolean;
  /** Source path of a rename or copy. */
  old_path: string | null;
}

export type FileStatus = "added" | "modified" | "deleted" | "renamed" | "copied";

export interface DiffHunk {
  header: string;
  lines: DiffLine[];
}

export interface DiffLine {
  kind: LineKind;
  content: string;
  old_line_no: number | null;
  new_line_no: number | null;
  /** The line has no trailing newline. */
  no_eol: boolean;
}

/** What the detail pane's diff belongs to when it shows a working-copy file. */
export interface DiffContext {
  kind: ChangeKind;
  path: string;
  oldPath: string | null;
}

export type HunkAction = "stage" | "unstage" | "discard";

export type LineKind = "add" | "remove" | "context";

export interface DiffStats {
  files_changed: number;
  insertions: number;
  deletions: number;
}

export interface RepoStatus {
  staged: StatusEntry[];
  unstaged: StatusEntry[];
  untracked: string[];
  /** Files with unresolved merge conflicts. */
  conflicted: string[];
  branch: string | null;
  ahead: number;
  behind: number;
}

export interface StatusEntry {
  path: string;
  status: FileStatus;
  /** Source path of a rename or copy. */
  old_path: string | null;
}

export type ChangeKind = "staged" | "unstaged" | "untracked";

export interface PushStatus {
  has_upstream: boolean;
  has_remote: boolean;
  branch_name: string;
  remote_name: string;
}

export interface PullResult {
  success: boolean;
  message: string;
  has_conflicts: boolean;
  conflict_files: string[];
}

// ─── Operations, conflicts, rebase ───

export type RepoOperation = "normal" | "merge" | "rebase" | "cherry-pick" | "revert";

export type ConflictKind = "text" | "binary" | "deleted-by-us" | "deleted-by-them";

export type ConflictSegment =
  | { type: "common"; lines: string[] }
  | { type: "conflict"; ours: string[]; base: string[]; theirs: string[] };

export interface ConflictFile {
  path: string;
  kind: ConflictKind;
  segments: ConflictSegment[];
  ends_with_newline: boolean;
}

/** How a conflict block is resolved. */
/** "ai": the assistant's proposal for the block. */
export type ConflictChoice = "ours" | "theirs" | "both" | "both-reversed" | "ai";

/** A problem the assistant found in changes about to be committed. */
export interface ReviewFinding {
  severity: "high" | "medium" | "low";
  file: string | null;
  line: number | null;
  message: string;
}

/** The assistant's proposal for one conflict block (index from 0). */
export interface BlockProposal {
  index: number;
  lines: string[];
  reason: string;
}

export interface RebaseCommit {
  oid: string;
  short_oid: string;
  author_name: string;
  subject: string;
  /** Paths the commit changes. */
  files: string[];
}

/** A local branch that may be done with (stale_branches). */
export interface StaleBranch {
  name: string;
  oid: string;
  upstream: string | null;
  remote: string | null;
  merge: string | null;
  merged: boolean;
  gone: boolean;
  timestamp: number;
  subject: string;
}

/** A repository at a glance (repo_summary). */
export interface RepoSummary {
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  staged: number;
  unstaged: number;
  untracked: number;
  conflicted: number;
  last_commit: number | null;
  subject: string | null;
}

/** Git Flow settings (the gitflow.* keys the git-flow tool uses too). */
export interface FlowConfig {
  main: string;
  develop: string;
  feature: string;
  release: string;
  hotfix: string;
  version_tag: string;
}

export interface FlowState {
  initialized: boolean;
  /** The settings, or suggested ones while not set up. */
  config: FlowConfig;
}

export type FlowKind = "feature" | "release" | "hotfix";

export interface FlowFinishResult {
  done: boolean;
  tag: string | null;
  conflict: PullResult | null;
  stopped_on: string | null;
}

/** A deleted branch, with what puts it back. */
export interface DeletedBranch {
  name: string;
  oid: string;
  remote: string | null;
  merge: string | null;
}

/** What merging one branch into another would do (merge_forecast). */
export interface MergeForecast {
  up_to_date: boolean;
  fast_forward: boolean;
  conflicts: string[];
}

/** Someone who wrote or co-wrote commits in the repository (repo_authors). */
export interface Author {
  name: string;
  email: string;
  commits: number;
}

/** A `fixup!` commit on the current branch and the one it folds into (pending_fixups). */
export interface PendingFixup {
  oid: string;
  subject: string;
  target: string;
  target_subject: string;
}

/** What fixing up a commit would mean (fixup_info). */
export interface FixupInfo {
  on_branch: boolean;
  /** Already in the upstream: rewriting it needs a force push. */
  pushed: boolean;
  /** A merge commit lies between it and HEAD. */
  merges: boolean;
}

export type RebaseAction = "pick" | "reword" | "edit" | "squash" | "fixup" | "drop";

/** An interactive rebase in progress (rebase_progress). */
export interface RebaseProgress {
  done: number;
  total: number;
  /** The commit it stopped at to be edited (not on a conflict). */
  editing: string | null;
  subject: string | null;
}

export interface RebaseStep {
  oid: string;
  action: RebaseAction;
  message: string | null;
  /** For a pick or reword followed by squash / fixup steps: the combined commit's message. */
  squash_message?: string | null;
}

// ─── Network ───

export interface Credentials {
  username: string;
  password: string;
  /** Let the system credential helpers store them once they work. */
  remember: boolean;
}

/** Progress reported by a running network command. */
export interface NetworkProgress {
  id: string;
  phase: string;
  percent: number | null;
  detail: string;
}

export type PullMode = "merge" | "rebase" | "ff-only";

/** Id and credentials passed to every network command. */
export interface NetworkCall {
  opId?: string;
  credentials?: Credentials | null;
}

export interface RemoteInfo {
  name: string;
  fetch_url: string;
  push_url: string;
}

// ─── Undo / redo ───

export type UndoKind =
  | "commit"
  | "amend"
  | "checkout"
  | "reset"
  | "merge"
  | "pull"
  | "rebase"
  | "cherry-pick"
  | "revert"
  | "other";

export interface UndoStep {
  kind: UndoKind;
  /** What the action was, from the reflog. */
  summary: string;
  /** HEAD the step expects. */
  head: string;
  target: string;
  mode: "soft" | "mixed" | "keep" | "checkout";
  /** The commits being left are already on a remote. */
  pushed: boolean;
}

export interface UndoState {
  head: string | null;
  undo: UndoStep | null;
}

// ─── File history and blame ───

export interface FileCommit {
  oid: string;
  short_oid: string;
  subject: string;
  author_name: string;
  author_email: string;
  timestamp: number;
  /** A, M, D, R, C, or "" when git lists none (merges). */
  status: string;
  path: string;
  old_path: string | null;
}

export interface BlameCommit {
  oid: string;
  short_oid: string;
  author_name: string;
  timestamp: number;
  summary: string;
  uncommitted: boolean;
}

export interface BlameLine {
  /** Index into BlameResult.commits. */
  commit: number;
  line_no: number;
  content: string;
}

export interface BlameResult {
  path: string;
  commits: BlameCommit[];
  lines: BlameLine[];
}

/** A file view in the detail pane. `rev` null means the working tree / HEAD. */
export interface FileView {
  mode: "history" | "blame" | "edit";
  path: string;
  rev: string | null;
}

// ─── Hosting services (GitHub, GitLab, Bitbucket) ───

export type ForgeKind = "github" | "gitlab" | "bitbucket" | "azure";

export interface ForgeRepo {
  kind: ForgeKind;
  host: string;
  /** Owner, group path or workspace. */
  owner: string;
  name: string;
  /** Local remote that points at it. */
  remote: string;
  web_url: string;
}

export interface PullRequest {
  number: number;
  title: string;
  html_url: string;
  draft: boolean;
  author: string;
  head_ref: string;
  head_sha: string | null;
  head_repo: string | null;
  same_repo: boolean;
  base_ref: string;
  updated_at: string;
  /** Asked to review it. */
  reviewers: string[];
}

export type CheckState = "success" | "failure" | "pending" | "neutral" | "none";

export interface Check {
  name: string;
  state: CheckState;
  url: string | null;
  description: string;
}

export interface CiStatus {
  /** Worst state of its checks; "none" without checks. */
  state: CheckState;
  checks: Check[];
}

export interface PrFile {
  path: string;
  status: string;
  additions: number;
  deletions: number;
}

export interface Review {
  author: string;
  state: "approved" | "changes_requested" | "commented";
  body: string;
  submitted_at: string;
}

export interface PrComment {
  author: string;
  body: string;
  created_at: string;
  path: string | null;
  line: number | null;
}

export interface PrDetail {
  pr: PullRequest;
  body: string;
  state: "open" | "merged" | "closed";
  files: PrFile[];
  reviews: Review[];
  comments: PrComment[];
  ci: CiStatus;
}

export type ReviewEvent = "approve" | "request_changes" | "comment";

export interface Issue {
  number: number;
  title: string;
  html_url: string;
  author: string;
  labels: string[];
  assignees: string[];
  updated_at: string;
}

export interface NewPullRequest {
  title: string;
  body: string;
  head: string;
  base: string;
  draft: boolean;
}

/** A named identity: who you are and how you sign (see identity.rs). */
export interface Profile {
  name: string;
  email: string;
  /** GPG key id, or for SSH the public key file / literal key. */
  signingKey: string | null;
  signingFormat: SigningFormat | null;
  sign: boolean;
  /** Private key used for SSH remotes in the repository. */
  sshKey: string | null;
}

export type SigningFormat = "openpgp" | "ssh" | "x509";

/** A profile as the app stores it, with a label and remote patterns. */
export interface SavedProfile extends Profile {
  id: string;
  label: string;
  /** Glob patterns matched against remote URLs, e.g. "github.com/acme/*". */
  remotePatterns: string[];
}

/** The identity in effect for a repository (or globally). */
export interface Identity {
  name: string;
  email: string;
  signing_key: string | null;
  signing_format: string | null;
  sign_commits: boolean;
  sign_tags: boolean;
  ssh_command: string | null;
  /** Config keys set in the repository itself. */
  local_keys: string[];
}

/** git's %G?: G good, U untrusted, B bad, X/Y expired, R revoked, E cannot check, N none. */
export type SignatureStatus = "G" | "U" | "B" | "X" | "Y" | "R" | "E" | "N";

export interface SignatureInfo {
  status: SignatureStatus;
  signer: string;
  key: string;
  fingerprint: string;
  detail: string;
}

// ─── Worktrees, submodules, LFS, bisect, reflog ───

export interface Worktree {
  path: string;
  head: string | null;
  /** Short branch name; null when detached. */
  branch: string | null;
  is_main: boolean;
  /** The worktree open in the app. */
  is_current: boolean;
  bare: boolean;
  locked: boolean;
  /** Its folder is gone. */
  prunable: boolean;
}

export type SubmoduleStatus = "ok" | "uninitialized" | "modified" | "conflict";

export interface Submodule {
  name: string;
  path: string;
  url: string;
  branch: string | null;
  head: string | null;
  status: SubmoduleStatus;
  /** Uncommitted changes inside it. */
  dirty: boolean;
}

export interface LfsFile {
  path: string;
  oid: string;
  downloaded: boolean;
}

export interface LfsStatus {
  installed: boolean;
  version: string | null;
  enabled: boolean;
  patterns: string[];
  files: LfsFile[];
}

export type LfsAction = "install" | "track" | "untrack" | "pull";

export interface BisectState {
  active: boolean;
  bad: string | null;
  good: string[];
  skipped: string[];
  /** Commit checked out for testing. */
  current: string | null;
  remaining: number | null;
  steps: number | null;
  /** First bad commit, once found. */
  culprit: string | null;
  only_skipped_left: boolean;
}

export type BisectTerm = "good" | "bad" | "skip";

export interface ReflogEntry {
  oid: string;
  short_oid: string;
  selector: string;
  action: string;
  message: string;
  timestamp: number;
  subject: string;
  /** No branch or tag reaches it any more. */
  unreachable: boolean;
}

/** A commit only one side of a comparison has. */
export interface CompareCommit {
  oid: string;
  short_oid: string;
  subject: string;
  author_name: string;
  timestamp: number;
}

export interface CompareResult {
  /** The commits the diff compares (with `sinceBase`, `from` is the merge base). */
  from: string;
  to: string;
  /** Where the two diverged, if they share history. */
  base: string | null;
  /** Commits in `to` but not in `from`, newest first (at most 200). */
  ahead: CompareCommit[];
  ahead_count: number;
  /** Commits in `from` but not in `to`. */
  behind_count: number;
  diff: DiffResult;
}

/** Two branches, tags or commits compared in the detail pane. */
export interface CompareState {
  from: string;
  to: string;
  fromLabel: string;
  toLabel: string;
  /** Only what `to` changed since the two diverged (else every difference). */
  sinceBase: boolean;
  result: CompareResult | null;
  loading: boolean;
  error: string | null;
}

export interface StashEntry {
  index: number;
  oid: string;
  /** The message given, or git's "WIP" line with the commit it was made on. */
  message: string;
  /** The branch it was made on. */
  branch: string | null;
  timestamp: number;
  /** Whether it holds untracked files. */
  untracked: boolean;
}

export interface PatchInfo {
  /** Subjects of the commits inside; empty for a plain diff. */
  commits: string[];
  files: { path: string; added: number; removed: number }[];
  /** Whether it applies to the working copy as it is now. */
  applies: boolean;
  /** Why it does not, as git says it. */
  problem: string | null;
}

/** A working-copy file as the in-app editor reads it. */
export interface WorkFile {
  content: string | null;
  exists: boolean;
  binary: boolean;
  too_large: boolean;
  size: number;
  stamp: string;
}

/** A key pair in ~/.ssh. */
export interface SshKey {
  /** File name of the private key ("id_ed25519"). */
  name: string;
  /** Path of the private key. */
  path: string;
  /** The public key line, as services want it. */
  public_key: string;
  kind: string;
  bits: number;
  /** "SHA256:…", as services show it. */
  fingerprint: string;
  comment: string;
  /** False when only the .pub file is there. */
  has_private: boolean;
}

export interface NewSshKey {
  name: string;
  kind: "ed25519" | "rsa";
  comment: string;
  /** Empty for none. */
  passphrase: string;
}

export interface SshTest {
  ok: boolean;
  /** The account the service recognized, when it says. */
  user: string | null;
  output: string;
}

export type TrackerKind = "jira" | "linear" | "azure";

export interface TrackerAccount {
  kind: TrackerKind;
  /** Jira: the site ("acme.atlassian.net"); Azure DevOps: the organization; Linear: "". */
  site: string;
  /** Jira: the account email. Empty otherwise. */
  username: string;
}

/** An issue or work item assigned to the user on a tracker. */
export interface TrackerIssue {
  kind: TrackerKind;
  /** "PROJ-12", "ENG-4", or the work item number. */
  key: string;
  title: string;
  url: string;
  status: string;
  /** Project (Jira, Azure DevOps) or team (Linear). */
  project: string;
  issue_type: string;
  updated_at: string;
  /** The branch name the tracker suggests (Linear does). */
  branch_name: string | null;
}
