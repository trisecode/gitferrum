//! Multi-step operations: merge, rebase (plain and interactive), cherry-pick
//! and revert — detecting which one is in progress and continuing, skipping
//! or aborting it.

use crate::error::AppError;
use crate::types::PullResult;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Folder (inside the git dir) for files an interactive rebase needs while
/// it runs: the todo list and reword messages. It must outlive app calls,
/// since a rebase can stop on a conflict and be continued much later.
const REBASE_WORK_DIR: &str = "gitferrum-rebase";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RepoOperation {
    Normal,
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl RepoOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            RepoOperation::Normal => "normal",
            RepoOperation::Merge => "merge",
            RepoOperation::Rebase => "rebase",
            RepoOperation::CherryPick => "cherry-pick",
            RepoOperation::Revert => "revert",
        }
    }
}

/// Run git without ever waiting on an editor or a terminal prompt.
pub(crate) fn git(repo_path: &Path, args: &[&str]) -> Result<Output, AppError> {
    Ok(Command::new("git")
        .current_dir(repo_path)
        .args(args)
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()?)
}

/// Run git and return its stdout, or its error message when it fails.
pub(crate) fn git_ok(repo_path: &Path, args: &[&str]) -> Result<String, AppError> {
    let out = git(repo_path, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(AppError::Git(stderr_or(&out, "git failed")))
    }
}

pub(crate) fn stderr_or(out: &Output, fallback: &str) -> String {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !err.is_empty() {
        return err;
    }
    let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if msg.is_empty() {
        fallback.to_string()
    } else {
        msg
    }
}

/// Absolute path of the repository's git dir (works for worktrees and
/// submodules, where `.git` is a file).
pub fn git_dir(repo_path: &Path) -> Result<PathBuf, AppError> {
    let out = git(repo_path, &["rev-parse", "--absolute-git-dir"])?;
    if !out.status.success() {
        return Err(AppError::Git(stderr_or(&out, "Not a git repository")));
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

pub fn current_operation(repo_path: &Path) -> RepoOperation {
    let Ok(dir) = git_dir(repo_path) else {
        return RepoOperation::Normal;
    };
    if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
        RepoOperation::Rebase
    } else if dir.join("MERGE_HEAD").exists() {
        RepoOperation::Merge
    } else if dir.join("CHERRY_PICK_HEAD").exists() {
        RepoOperation::CherryPick
    } else if dir.join("REVERT_HEAD").exists() {
        RepoOperation::Revert
    } else {
        RepoOperation::Normal
    }
}

/// Files with unresolved conflicts.
pub fn conflict_files(repo_path: &Path) -> Vec<String> {
    git(repo_path, &["diff", "--name-only", "-z", "--diff-filter=U"])
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split('\0')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Turn the output of a step that may stop on conflicts into a result.
pub(crate) fn outcome(
    repo_path: &Path,
    out: Output,
    done_msg: &str,
) -> Result<PullResult, AppError> {
    let conflicts = conflict_files(repo_path);
    if !conflicts.is_empty() {
        return Ok(PullResult {
            success: false,
            message: "Conflicts detected. Resolve them, then continue.".into(),
            has_conflicts: true,
            conflict_files: conflicts,
        });
    }
    if out.status.success() {
        if current_operation(repo_path) == RepoOperation::Normal {
            cleanup_rebase_files(repo_path);
        }
        return Ok(PullResult {
            success: true,
            message: done_msg.into(),
            has_conflicts: false,
            conflict_files: vec![],
        });
    }
    Err(AppError::Git(stderr_or(&out, "Operation failed")))
}

pub fn abort_operation(repo_path: &Path) -> Result<(), AppError> {
    let args: &[&str] = match current_operation(repo_path) {
        RepoOperation::Normal => return Ok(()),
        RepoOperation::Merge => &["merge", "--abort"],
        RepoOperation::Rebase => &["rebase", "--abort"],
        RepoOperation::CherryPick => &["cherry-pick", "--abort"],
        RepoOperation::Revert => &["revert", "--abort"],
    };
    let out = git(repo_path, args)?;
    if !out.status.success() {
        return Err(AppError::Git(stderr_or(&out, "Abort failed")));
    }
    cleanup_rebase_files(repo_path);
    Ok(())
}

/// Continue after conflicts were resolved and staged.
pub fn continue_operation(repo_path: &Path) -> Result<PullResult, AppError> {
    let remaining = conflict_files(repo_path);
    if !remaining.is_empty() {
        return Ok(PullResult {
            success: false,
            message: "Resolve all conflicts before continuing.".into(),
            has_conflicts: true,
            conflict_files: remaining,
        });
    }
    let operation = current_operation(repo_path);
    // Stopped to edit: git takes staged changes into the commit, but refuses
    // unstaged ones with a message about conflicts.
    if operation == RepoOperation::Rebase
        && rebase_progress(repo_path).is_some_and(|p| p.editing.is_some())
        && !git(repo_path, &["diff", "--quiet"])?.status.success()
    {
        return Err(AppError::Other("unstaged-while-editing".into()));
    }
    let args: &[&str] = match operation {
        RepoOperation::Normal => return Err(AppError::Other("No operation in progress".into())),
        // The prepared MERGE_MSG is used as is.
        RepoOperation::Merge => &["commit", "--no-edit"],
        RepoOperation::Rebase => &["rebase", "--continue"],
        RepoOperation::CherryPick => &["cherry-pick", "--continue"],
        RepoOperation::Revert => &["revert", "--continue"],
    };
    let out = git(repo_path, args)?;
    outcome(repo_path, out, "Operation completed")
}

/// Skip the commit currently being applied (rebase / cherry-pick / revert).
pub fn skip_operation(repo_path: &Path) -> Result<PullResult, AppError> {
    let args: &[&str] = match current_operation(repo_path) {
        RepoOperation::Rebase => &["rebase", "--skip"],
        RepoOperation::CherryPick => &["cherry-pick", "--skip"],
        RepoOperation::Revert => &["revert", "--skip"],
        _ => return Err(AppError::Other("Nothing to skip".into())),
    };
    let out = git(repo_path, args)?;
    outcome(repo_path, out, "Commit skipped")
}

// ─── Rebase ─────────────────────────────────────────────────────────────────

/// Where an interactive rebase stands.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RebaseProgress {
    /// Steps applied, the current one included.
    pub done: u32,
    pub total: u32,
    /// The commit it stopped at to be edited, when it did (not on a
    /// conflict), and its subject.
    pub editing: Option<String>,
    pub subject: Option<String>,
}

/// The interactive rebase in progress, if any.
pub fn rebase_progress(repo_path: &Path) -> Option<RebaseProgress> {
    let dir = git_dir(repo_path).ok()?.join("rebase-merge");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let num = |name: &str| read(name).and_then(|s| s.trim().parse().ok());
    let total = num("end")?;
    let done = num("msgnum").unwrap_or(0);
    // "amend" holds the commit git stopped at for `edit` (also for a
    // failed `exec`, which leaves no conflicts either); a conflict stop
    // writes none.
    let editing = read("amend")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && conflict_files(repo_path).is_empty());
    let subject = editing.as_deref().and_then(|oid| {
        git_ok(repo_path, &["log", "-1", "--format=%s", oid])
            .ok()
            .map(|s| s.trim().to_string())
    });
    Some(RebaseProgress {
        done,
        total,
        editing,
        subject,
    })
}

/// Rebase the current branch onto `upstream` (a branch, tag or commit).
pub fn rebase_onto(repo_path: &Path, upstream: &str) -> Result<PullResult, AppError> {
    let out = git(repo_path, &["rebase", "--autostash", upstream])?;
    outcome(repo_path, out, "Rebase completed")
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RebaseCommit {
    pub oid: String,
    pub short_oid: String,
    pub author_name: String,
    pub subject: String,
    /// Paths the commit changes (both sides of a rename), so the dialog can
    /// warn when a reorder puts a commit before one it builds on.
    pub files: Vec<String>,
}

/// Commits that an interactive rebase on top of `base` would rewrite, oldest
/// first (the order they are applied in).
pub fn rebase_plan(repo_path: &Path, base: &str) -> Result<Vec<RebaseCommit>, AppError> {
    validate_rebase_base(repo_path, base)?;
    let range = format!("{base}..HEAD");
    let out = git(
        repo_path,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--reverse",
            "--no-renames",
            "--name-only",
            "--format=%x01%H%x00%h%x00%an%x00%s",
            &range,
        ],
    )?;
    if !out.status.success() {
        return Err(AppError::Git(stderr_or(&out, "Could not list commits")));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\x01')
        .filter_map(|entry| {
            let mut lines = entry.lines();
            let mut p = lines.next()?.splitn(4, '\0');
            Some(RebaseCommit {
                oid: p.next()?.to_string(),
                short_oid: p.next()?.to_string(),
                author_name: p.next()?.to_string(),
                subject: p.next().unwrap_or("").to_string(),
                files: lines
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect(),
            })
        })
        .collect())
}

fn validate_rebase_base(repo_path: &Path, base: &str) -> Result<(), AppError> {
    if current_operation(repo_path) != RepoOperation::Normal {
        return Err(AppError::Other(
            "Finish or abort the operation in progress first.".into(),
        ));
    }
    let is_ancestor = git(repo_path, &["merge-base", "--is-ancestor", base, "HEAD"])?;
    if !is_ancestor.status.success() {
        return Err(AppError::Other(
            "The selected commit is not part of the current branch.".into(),
        ));
    }
    let merges = git(
        repo_path,
        &["rev-list", "--merges", &format!("{base}..HEAD")],
    )?;
    if !String::from_utf8_lossy(&merges.stdout).trim().is_empty() {
        return Err(AppError::Other(
            "The range contains merge commits, which interactive rebase would flatten. Pick a newer base commit.".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RebaseAction {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
    /// Stop after applying it, to change it (files, or split it in several).
    Edit,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct RebaseStep {
    pub oid: String,
    pub action: RebaseAction,
    /// New message, for `reword`.
    pub message: Option<String>,
    /// For a pick or reword: the message of the commit it becomes once the
    /// squash / fixup steps right after it are folded in (git's default,
    /// the messages one after the other, when absent).
    #[serde(default)]
    pub squash_message: Option<String>,
}

/// Run `git rebase -i` with a todo list prepared by the UI.
///
/// The todo file is written beforehand and copied over git's own by
/// GIT_SEQUENCE_EDITOR. A reword becomes `pick` + an `exec` that amends the
/// message from a file, so no interactive editor is ever needed; squash keeps
/// git's combined message.
pub fn interactive_rebase(
    repo_path: &Path,
    base: &str,
    steps: &[RebaseStep],
) -> Result<PullResult, AppError> {
    let plan = rebase_plan(repo_path, base)?;

    let mut planned: Vec<&str> = plan.iter().map(|c| c.oid.as_str()).collect();
    let mut given: Vec<&str> = steps.iter().map(|s| s.oid.as_str()).collect();
    planned.sort_unstable();
    given.sort_unstable();
    if planned != given {
        return Err(AppError::Other(
            "The branch changed since the rebase was planned. Reopen the dialog.".into(),
        ));
    }
    if let Some(first) = steps.iter().find(|s| s.action != RebaseAction::Drop) {
        if matches!(first.action, RebaseAction::Squash | RebaseAction::Fixup) {
            return Err(AppError::Other(
                "The first commit cannot be squashed: there is nothing before it to squash into."
                    .into(),
            ));
        }
    }

    let work = git_dir(repo_path)?.join(REBASE_WORK_DIR);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)?;

    let amend = |file: &Path| {
        format!(
            "exec git commit --amend --only --allow-empty --no-verify -F {}\n",
            shell_quote(file)
        )
    };
    let mut todo = String::new();
    // A combined message waits for the end of its squash group.
    let mut pending: Option<PathBuf> = None;
    for (i, step) in steps.iter().enumerate() {
        if matches!(
            step.action,
            RebaseAction::Pick | RebaseAction::Reword | RebaseAction::Edit
        ) {
            if let Some(file) = pending.take() {
                todo.push_str(&amend(&file));
            }
        }
        let verb = match step.action {
            RebaseAction::Pick | RebaseAction::Reword => "pick",
            RebaseAction::Squash => "squash",
            RebaseAction::Fixup => "fixup",
            RebaseAction::Drop => "drop",
            RebaseAction::Edit => "edit",
        };
        todo.push_str(&format!("{verb} {}\n", step.oid));

        if step.action == RebaseAction::Reword {
            let message = step.message.as_deref().unwrap_or("").trim();
            if message.is_empty() {
                return Err(AppError::Other("A reworded commit needs a message.".into()));
            }
            let msg_file = work.join(format!("msg-{i}"));
            std::fs::write(&msg_file, format!("{message}\n"))?;
            todo.push_str(&amend(&msg_file));
        }
        if matches!(
            step.action,
            RebaseAction::Pick | RebaseAction::Reword | RebaseAction::Edit
        ) {
            if let Some(m) = step.squash_message.as_deref().map(str::trim) {
                if !m.is_empty() {
                    let file = work.join(format!("squash-{i}"));
                    std::fs::write(&file, format!("{m}\n"))?;
                    pending = Some(file);
                }
            }
        }
    }
    if let Some(file) = pending.take() {
        todo.push_str(&amend(&file));
    }
    let todo_file = work.join("todo");
    std::fs::write(&todo_file, todo)?;

    let out = Command::new("git")
        .current_dir(repo_path)
        .args(["rebase", "-i", "--autostash", base])
        .env(
            "GIT_SEQUENCE_EDITOR",
            format!("cp {}", shell_quote(&todo_file)),
        )
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()?;
    outcome(repo_path, out, "Rebase completed")
}

/// Single-quote a path for the POSIX shell git uses for editors and `exec`
/// (also on Windows, where Git ships its own sh).
fn shell_quote(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn cleanup_rebase_files(repo_path: &Path) {
    if let Ok(dir) = git_dir(repo_path) {
        let _ = std::fs::remove_dir_all(dir.join(REBASE_WORK_DIR));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub fn run(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    pub fn new_repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        run(r, &["init", "-q", "-b", "main"]);
        run(r, &["config", "user.name", "Test User"]);
        run(r, &["config", "user.email", "test@test.com"]);
        run(r, &["config", "commit.gpgsign", "false"]);
        tmp
    }

    pub fn commit_file(repo: &Path, name: &str, content: &str, msg: &str) {
        fs::write(repo.join(name), content).unwrap();
        run(repo, &["add", name]);
        run(repo, &["commit", "-q", "-m", msg]);
    }

    fn subjects(repo: &Path, range: &str) -> Vec<String> {
        run(repo, &["log", "--reverse", "--format=%s", range])
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// base ← a ← b ← c ← d on main
    fn linear_repo() -> (tempfile::TempDir, String) {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "base.txt", "base\n", "base");
        let base = run(r, &["rev-parse", "HEAD"]);
        for name in ["a", "b", "c", "d"] {
            commit_file(r, &format!("{name}.txt"), &format!("{name}\n"), name);
        }
        (tmp, base)
    }

    fn step(oid: &str, action: RebaseAction, message: Option<&str>) -> RebaseStep {
        RebaseStep {
            oid: oid.into(),
            action,
            message: message.map(str::to_string),
            squash_message: None,
        }
    }

    #[test]
    fn plan_lists_commits_oldest_first() {
        let (tmp, base) = linear_repo();
        let plan = rebase_plan(tmp.path(), &base).unwrap();
        let subjects: Vec<_> = plan.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["a", "b", "c", "d"]);
    }

    #[test]
    fn plan_lists_the_files_each_commit_changes() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "base.txt", "0\n", "base");
        let base = run(r, &["rev-parse", "HEAD"]);
        commit_file(r, "a.txt", "1\n", "one");
        fs::create_dir(r.join("dir")).unwrap();
        commit_file(r, "dir/ñ b.txt", "2\n", "two");
        run(r, &["mv", "a.txt", "c.txt"]);
        run(r, &["commit", "-qm", "rename"]);
        let plan = rebase_plan(r, &base).unwrap();
        let files: Vec<_> = plan.iter().map(|c| c.files.clone()).collect();
        assert_eq!(files[0], ["a.txt"]);
        assert_eq!(files[1], ["dir/ñ b.txt"]);
        assert_eq!(files[2], ["a.txt", "c.txt"]);
        assert_eq!(plan[2].subject, "rename");
    }

    #[test]
    fn interactive_reorder_drop_squash_reword() {
        let (tmp, base) = linear_repo();
        let r = tmp.path();
        let p = rebase_plan(r, &base).unwrap();
        let steps = vec![
            step(
                &p[1].oid,
                RebaseAction::Reword,
                Some("B renamed\n\nwith a body"),
            ),
            step(&p[0].oid, RebaseAction::Pick, None),
            step(&p[2].oid, RebaseAction::Fixup, None),
            step(&p[3].oid, RebaseAction::Drop, None),
        ];
        let res = interactive_rebase(r, &base, &steps).unwrap();
        assert!(res.success, "{}", res.message);
        assert_eq!(subjects(r, &format!("{base}..HEAD")), ["B renamed", "a"]);
        assert_eq!(
            run(r, &["log", "-1", "--format=%b", "HEAD~1"]),
            "with a body"
        );
        // fixup folded c into a; d is gone
        assert!(r.join("c.txt").exists());
        assert!(!r.join("d.txt").exists());
        assert_eq!(current_operation(r), RepoOperation::Normal);
        assert!(!git_dir(r).unwrap().join(REBASE_WORK_DIR).exists());
    }

    #[test]
    fn squash_groups_take_their_combined_message() {
        let (tmp, base) = linear_repo();
        let r = tmp.path();
        let p = rebase_plan(r, &base).unwrap();
        let mut a = step(&p[0].oid, RebaseAction::Pick, None);
        a.squash_message = Some("feat: a and b together\n\nOne change.".into());
        let mut c = step(&p[2].oid, RebaseAction::Pick, None);
        // Blank: git's own combined message.
        c.squash_message = Some("  ".into());
        let steps = vec![
            a,
            step(&p[1].oid, RebaseAction::Squash, None),
            c,
            step(&p[3].oid, RebaseAction::Squash, None),
        ];
        let res = interactive_rebase(r, &base, &steps).unwrap();
        assert!(res.success, "{}", res.message);
        assert_eq!(
            subjects(r, &format!("{base}..HEAD")),
            ["feat: a and b together", "c"]
        );
        assert_eq!(
            run(r, &["log", "-1", "--format=%b", "HEAD~1"]),
            "One change."
        );
        assert!(run(r, &["log", "-1", "--format=%B", "HEAD"]).contains('d'));
        assert!(r.join("b.txt").exists() && r.join("d.txt").exists());
    }

    #[test]
    fn stops_to_edit_and_takes_staged_changes_into_the_commit() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "a");
        commit_file(r, "b.txt", "b\n", "b");
        commit_file(r, "c.txt", "c\n", "c");
        let plan = rebase_plan(r, "HEAD~2").unwrap();
        let steps: Vec<RebaseStep> = plan
            .iter()
            .map(|c| RebaseStep {
                oid: c.oid.clone(),
                action: if c.subject == "b" {
                    RebaseAction::Edit
                } else {
                    RebaseAction::Pick
                },
                message: None,
                squash_message: None,
            })
            .collect();
        let b = plan[0].oid.clone();

        let res = interactive_rebase(r, "HEAD~2", &steps).unwrap();
        assert!(res.success && !res.has_conflicts);
        assert_eq!(current_operation(r), RepoOperation::Rebase);
        let p = rebase_progress(r).unwrap();
        assert_eq!((p.done, p.total), (1, 2));
        assert_eq!(p.editing.as_deref(), Some(b.as_str()));
        assert_eq!(p.subject.as_deref(), Some("b"));

        // Unstaged changes are refused with a clear reason...
        fs::write(r.join("b.txt"), "b changed\n").unwrap();
        assert!(
            matches!(continue_operation(r), Err(AppError::Other(m)) if m == "unstaged-while-editing")
        );
        // ...staged ones go into the commit.
        run(r, &["add", "b.txt"]);
        let res = continue_operation(r).unwrap();
        assert!(res.success);
        assert_eq!(current_operation(r), RepoOperation::Normal);
        assert!(rebase_progress(r).is_none());
        assert_eq!(run(r, &["log", "--format=%s"]), "c\nb\na");
        assert_eq!(run(r, &["show", "HEAD~1:b.txt"]), "b changed");
    }

    #[test]
    fn first_step_cannot_be_squash() {
        let (tmp, base) = linear_repo();
        let p = rebase_plan(tmp.path(), &base).unwrap();
        let mut steps: Vec<_> = p
            .iter()
            .map(|c| step(&c.oid, RebaseAction::Pick, None))
            .collect();
        steps[0].action = RebaseAction::Squash;
        assert!(interactive_rebase(tmp.path(), &base, &steps).is_err());
    }

    #[test]
    fn stale_plan_is_rejected() {
        let (tmp, base) = linear_repo();
        let p = rebase_plan(tmp.path(), &base).unwrap();
        let steps: Vec<_> = p
            .iter()
            .skip(1)
            .map(|c| step(&c.oid, RebaseAction::Pick, None))
            .collect();
        assert!(interactive_rebase(tmp.path(), &base, &steps).is_err());
    }

    /// main: base ← m (edits f); feature: base ← x (edits f differently)
    fn diverged_repo() -> tempfile::TempDir {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "f.txt", "one\n", "base");
        run(r, &["checkout", "-q", "-b", "feature"]);
        commit_file(r, "f.txt", "feature\n", "x");
        run(r, &["checkout", "-q", "main"]);
        commit_file(r, "f.txt", "main\n", "m");
        run(r, &["checkout", "-q", "feature"]);
        tmp
    }

    #[test]
    fn rebase_conflict_then_abort() {
        let tmp = diverged_repo();
        let r = tmp.path();
        let res = rebase_onto(r, "main").unwrap();
        assert!(res.has_conflicts);
        assert_eq!(res.conflict_files, ["f.txt"]);
        assert_eq!(current_operation(r), RepoOperation::Rebase);

        abort_operation(r).unwrap();
        assert_eq!(current_operation(r), RepoOperation::Normal);
        assert_eq!(fs::read_to_string(r.join("f.txt")).unwrap(), "feature\n");
    }

    #[test]
    fn rebase_conflict_then_continue() {
        let tmp = diverged_repo();
        let r = tmp.path();
        rebase_onto(r, "main").unwrap();

        // Continuing with unresolved conflicts is refused, not attempted.
        assert!(continue_operation(r).unwrap().has_conflicts);

        fs::write(r.join("f.txt"), "resolved\n").unwrap();
        run(r, &["add", "f.txt"]);
        let res = continue_operation(r).unwrap();
        assert!(res.success, "{}", res.message);
        assert_eq!(current_operation(r), RepoOperation::Normal);
        assert_eq!(subjects(r, "main~1..HEAD"), ["m", "x"]);
    }

    #[test]
    fn merge_conflict_continue_commits_merge() {
        let tmp = diverged_repo();
        let r = tmp.path();
        run(r, &["checkout", "-q", "main"]);
        let out = git(r, &["merge", "feature"]).unwrap();
        assert!(!out.status.success());
        assert_eq!(current_operation(r), RepoOperation::Merge);

        fs::write(r.join("f.txt"), "both\n").unwrap();
        run(r, &["add", "f.txt"]);
        assert!(continue_operation(r).unwrap().success);
        assert_eq!(run(r, &["rev-list", "--count", "--merges", "HEAD"]), "1");
    }

    #[test]
    fn merge_range_is_rejected() {
        let tmp = diverged_repo();
        let r = tmp.path();
        run(r, &["checkout", "-q", "main"]);
        let base = run(r, &["rev-parse", "HEAD~1"]);
        let _ = git(r, &["merge", "feature"]);
        fs::write(r.join("f.txt"), "both\n").unwrap();
        run(r, &["add", "f.txt"]);
        continue_operation(r).unwrap();
        assert!(rebase_plan(r, &base).is_err());
    }
}
