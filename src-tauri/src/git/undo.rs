//! Undo and redo of the last action that moved HEAD, read from the reflog.
//!
//! The reflog already records every commit, amend, checkout, reset, merge,
//! pull, rebase, cherry-pick and revert, with the commit HEAD pointed at
//! before. Undo moves back to it; the step it returns is the redo. A step
//! carries the HEAD it expects, so nothing runs when the repository changed
//! in between (a commit made in a terminal, say).

use crate::error::AppError;
use crate::git::operation::{current_operation, git, RepoOperation};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoKind {
    Commit,
    Amend,
    Checkout,
    Reset,
    Merge,
    Pull,
    Rebase,
    CherryPick,
    Revert,
    Other,
}

/// How a step restores the previous state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestoreMode {
    /// `reset --soft`: the undone commit's changes stay staged.
    Soft,
    /// `reset --mixed`: they stay in the working tree.
    Mixed,
    /// `reset --keep`: files follow, local changes are kept (or it refuses).
    Keep,
    /// `checkout <target>`.
    Checkout,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UndoStep {
    pub kind: UndoKind,
    /// What the action was, from the reflog ("fix login", "main to feature").
    pub summary: String,
    /// HEAD the step expects; it refuses to run if HEAD moved since.
    pub head: String,
    /// Commit (or, for a checkout, branch) to go back to.
    pub target: String,
    pub mode: RestoreMode,
    /// The commits being left are already on a remote.
    pub pushed: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct UndoState {
    pub head: Option<String>,
    pub undo: Option<UndoStep>,
}

fn out(repo: &Path, args: &[&str]) -> Option<String> {
    let o = git(repo, args).ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn head_oid(repo: &Path) -> Option<String> {
    out(repo, &["rev-parse", "--verify", "-q", "HEAD"]).filter(|s| !s.is_empty())
}

struct Entry {
    oid: String,
    subject: String,
}

fn reflog(repo: &Path, refname: &str) -> Vec<Entry> {
    out(
        repo,
        &[
            "reflog",
            "show",
            "--format=%H%x1f%gs",
            "-n",
            "50",
            refname,
            "--",
        ],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| {
        let (oid, subject) = l.split_once('\x1f')?;
        Some(Entry {
            oid: oid.to_string(),
            subject: subject.to_string(),
        })
    })
    .collect()
}

/// Our own undo/redo resets are logged as
/// "gitferrum <kind> <mode>: <summary>: <git's own suffix>", so undoing them
/// again repeats the original kind and mode instead of being treated as a
/// plain reset (which would, say, drop a redone commit's changes).
fn reflog_action(step: &UndoStep, mode: RestoreMode) -> String {
    format!(
        "gitferrum {} {}: {}",
        enum_name(&step.kind),
        enum_name(&mode),
        step.summary
    )
}

fn enum_name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn parse_tagged(subject: &str) -> Option<(UndoKind, RestoreMode, String)> {
    let rest = subject.strip_prefix("gitferrum ")?;
    // git appends its own ": moving to <oid>" or ": updating HEAD".
    let body = rest.rsplit_once(": ").map(|(b, _)| b).unwrap_or(rest);
    let (tags, summary) = body.split_once(": ").unwrap_or((body, ""));
    let (kind, mode) = tags.split_once(' ')?;
    let kind = serde_json::from_value(serde_json::Value::String(kind.into())).ok()?;
    let mode = serde_json::from_value(serde_json::Value::String(mode.into())).ok()?;
    Some((kind, mode, summary.to_string()))
}

/// Kind of action and its description from a reflog subject.
fn classify(subject: &str) -> (UndoKind, String) {
    let (head, rest) = subject.split_once(": ").unwrap_or(("", subject));
    // "merge <branch>: <how>" names the branch before the colon.
    let rest = match head.strip_prefix("merge ") {
        Some(branch) => branch.to_string(),
        None => rest.to_string(),
    };
    let kind = if subject.starts_with("commit (amend)") {
        UndoKind::Amend
    } else if subject.starts_with("commit (merge)") || subject.starts_with("merge ") {
        UndoKind::Merge
    } else if subject.starts_with("commit") {
        UndoKind::Commit
    } else if subject.starts_with("reset") {
        UndoKind::Reset
    } else if subject.starts_with("pull") {
        UndoKind::Pull
    } else if subject.starts_with("rebase") {
        UndoKind::Rebase
    } else if subject.starts_with("cherry-pick") {
        UndoKind::CherryPick
    } else if subject.starts_with("revert") {
        UndoKind::Revert
    } else {
        UndoKind::Other
    };
    (kind, rest)
}

/// "checkout: moving from A to B" → (A, B).
fn parse_checkout(subject: &str) -> Option<(String, String)> {
    let rest = subject.strip_prefix("checkout: moving from ")?;
    let (from, to) = rest.rsplit_once(" to ")?;
    Some((from.to_string(), to.to_string()))
}

fn has_staged(repo: &Path) -> bool {
    git(repo, &["diff", "--cached", "--quiet"])
        .map(|o| o.status.code() == Some(1))
        .unwrap_or(false)
}

fn has_unstaged(repo: &Path) -> bool {
    git(repo, &["diff", "--quiet"])
        .map(|o| o.status.code() == Some(1))
        .unwrap_or(false)
}

/// Whether a remote-tracking branch already contains `oid`.
fn on_remote(repo: &Path, oid: &str) -> bool {
    out(
        repo,
        &[
            "for-each-ref",
            "--count=1",
            "--contains",
            oid,
            "--format=x",
            "refs/remotes",
        ],
    )
    .is_some_and(|s| !s.is_empty())
}

/// What "undo" would do now, and the current HEAD.
pub fn undo_state(repo: &Path) -> UndoState {
    let head = head_oid(repo);
    let undo = head.as_deref().and_then(|h| compute_undo(repo, h));
    UndoState { head, undo }
}

fn compute_undo(repo: &Path, head: &str) -> Option<UndoStep> {
    if current_operation(repo) != RepoOperation::Normal {
        return None;
    }
    let head_log = reflog(repo, "HEAD");
    if let Some((from, to)) = head_log.first().and_then(|e| parse_checkout(&e.subject)) {
        if head_log[0].oid == head && from != to {
            return Some(UndoStep {
                kind: UndoKind::Checkout,
                summary: format!("{to} ← {from}"),
                head: head.to_string(),
                target: from,
                mode: RestoreMode::Checkout,
                pushed: false,
            });
        }
    }

    // On a branch its own reflog is used: a rebase leaves many HEAD entries
    // but a single branch entry.
    let entries = match out(repo, &["symbolic-ref", "-q", "HEAD"]) {
        Some(branch) => reflog(repo, &branch),
        None => head_log,
    };
    if entries.first()?.oid != head {
        return None;
    }
    // Skip entries that did not move anything (e.g. "reset: moving to HEAD").
    let i = (0..entries.len().saturating_sub(1)).find(|&i| entries[i].oid != entries[i + 1].oid)?;
    let (kind, summary, tagged_mode) = match parse_tagged(&entries[i].subject) {
        Some((kind, mode, summary)) => (kind, summary, Some(mode)),
        None => {
            let (kind, summary) = classify(&entries[i].subject);
            (kind, summary, None)
        }
    };
    let mode = match kind {
        _ if tagged_mode.is_some() => tagged_mode.unwrap_or(RestoreMode::Keep),
        UndoKind::Commit | UndoKind::Amend => RestoreMode::Soft,
        // Undoing a reset keeps whatever it left: staged or unstaged changes.
        UndoKind::Reset if has_staged(repo) => RestoreMode::Soft,
        UndoKind::Reset if has_unstaged(repo) => RestoreMode::Mixed,
        _ => RestoreMode::Keep,
    };
    let target = entries[i + 1].oid.clone();
    // Commits that disappear from the branch and are already on a remote.
    let pushed = kind != UndoKind::Reset
        && out(repo, &["merge-base", "--is-ancestor", head, &target]).is_none()
        && on_remote(repo, head);
    Some(UndoStep {
        kind,
        summary,
        head: head.to_string(),
        target,
        mode,
        pushed,
    })
}

fn state_changed() -> AppError {
    AppError::Network {
        code: "state-changed",
        detail: "The repository changed since".into(),
    }
}

/// Run an undo (or redo) step; returns the step that reverses it.
pub fn apply(repo: &Path, step: &UndoStep) -> Result<UndoStep, AppError> {
    if head_oid(repo).as_deref() != Some(step.head.as_str())
        || current_operation(repo) != RepoOperation::Normal
    {
        return Err(state_changed());
    }
    let run = |args: &[&str]| -> Result<(), AppError> {
        let o = git(repo, args)?;
        if o.status.success() {
            Ok(())
        } else {
            Err(AppError::Git(
                String::from_utf8_lossy(&o.stderr).trim().to_string(),
            ))
        }
    };

    let (back_to, mode) = match step.mode {
        RestoreMode::Checkout => {
            let current = out(repo, &["symbolic-ref", "-q", "--short", "HEAD"])
                .unwrap_or_else(|| step.head.clone());
            run(&["checkout", "--quiet", &step.target, "--"])?;
            (current, RestoreMode::Checkout)
        }
        mode => {
            let flag = match mode {
                RestoreMode::Soft => "--soft",
                RestoreMode::Mixed => "--mixed",
                _ => "--keep",
            };
            let o = std::process::Command::new("git")
                .current_dir(repo)
                .args(["reset", "--quiet", flag, &step.target, "--"])
                .env("GIT_REFLOG_ACTION", reflog_action(step, mode))
                .output()?;
            if !o.status.success() {
                return Err(AppError::Git(
                    String::from_utf8_lossy(&o.stderr).trim().to_string(),
                ));
            }
            (step.head.clone(), mode)
        }
    };
    let head = head_oid(repo).ok_or_else(state_changed)?;
    Ok(UndoStep {
        kind: step.kind,
        summary: step.summary.clone(),
        head,
        target: back_to,
        mode,
        pushed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    fn head(r: &Path) -> String {
        run(r, &["rev-parse", "HEAD"])
    }

    #[test]
    fn undo_commit_keeps_changes_staged_and_redo_restores_it() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "first");
        let first = head(r);
        commit_file(r, "a.txt", "2\n", "second");
        let second = head(r);

        let step = undo_state(r).undo.unwrap();
        assert_eq!(step.kind, UndoKind::Commit);
        assert_eq!(step.summary, "second");
        assert_eq!(step.mode, RestoreMode::Soft);
        assert!(!step.pushed);

        let redo = apply(r, &step).unwrap();
        assert_eq!(head(r), first);
        assert_eq!(run(r, &["diff", "--cached", "--name-only"]), "a.txt");

        apply(r, &redo).unwrap();
        assert_eq!(head(r), second);
        assert_eq!(run(r, &["status", "--porcelain"]), "");

        // Undoing the redo is an undo of the commit again: changes stay staged.
        let again = undo_state(r).undo.unwrap();
        assert_eq!(
            (again.kind, again.mode, again.summary.as_str()),
            (UndoKind::Commit, RestoreMode::Soft, "second")
        );
        apply(r, &again).unwrap();
        assert_eq!(head(r), first);
        assert_eq!(run(r, &["diff", "--cached", "--name-only"]), "a.txt");
    }

    #[test]
    fn initial_commit_cannot_be_undone() {
        let tmp = new_repo();
        commit_file(tmp.path(), "a.txt", "1\n", "first");
        assert!(undo_state(tmp.path()).undo.is_none());
    }

    #[test]
    fn undo_checkout_goes_back_to_the_previous_branch() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "first");
        run(r, &["checkout", "-q", "-b", "feature"]);
        let step = undo_state(r).undo.unwrap();
        assert_eq!(step.kind, UndoKind::Checkout);
        assert_eq!(step.target, "main");
        let redo = apply(r, &step).unwrap();
        assert_eq!(run(r, &["branch", "--show-current"]), "main");
        assert_eq!(redo.target, "feature");
        apply(r, &redo).unwrap();
        assert_eq!(run(r, &["branch", "--show-current"]), "feature");
    }

    #[test]
    fn undo_amend_and_hard_reset() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "first");
        commit_file(r, "a.txt", "2\n", "second");
        let second = head(r);
        run(r, &["commit", "-q", "--amend", "-m", "second v2"]);
        let step = undo_state(r).undo.unwrap();
        assert_eq!(step.kind, UndoKind::Amend);
        apply(r, &step).unwrap();
        assert_eq!(head(r), second);

        run(r, &["reset", "-q", "--hard", "HEAD~1"]);
        let step = undo_state(r).undo.unwrap();
        assert_eq!((step.kind, step.mode), (UndoKind::Reset, RestoreMode::Keep));
        apply(r, &step).unwrap();
        assert_eq!(head(r), second);
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "2\n");
    }

    #[test]
    fn undo_merge_and_detect_pushed_commits() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "first");
        let before = head(r);
        run(r, &["checkout", "-q", "-b", "feature"]);
        commit_file(r, "b.txt", "b\n", "feature work");
        run(r, &["checkout", "-q", "main"]);
        run(r, &["merge", "-q", "--no-ff", "--no-edit", "feature"]);

        let step = undo_state(r).undo.unwrap();
        assert_eq!((step.kind, step.mode), (UndoKind::Merge, RestoreMode::Keep));
        assert!(!step.pushed);
        run(r, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        assert!(undo_state(r).undo.unwrap().pushed);

        apply(r, &step).unwrap();
        assert_eq!(head(r), before);
        assert!(!r.join("b.txt").exists());
    }

    #[test]
    fn stale_step_is_refused() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "first");
        commit_file(r, "a.txt", "2\n", "second");
        let step = undo_state(r).undo.unwrap();
        commit_file(r, "a.txt", "3\n", "third");
        assert!(matches!(
            apply(r, &step),
            Err(AppError::Network {
                code: "state-changed",
                ..
            })
        ));
    }

    #[test]
    fn parses_reflog_subjects() {
        assert_eq!(
            parse_checkout("checkout: moving from main to feature/x"),
            Some(("main".into(), "feature/x".into()))
        );
        assert_eq!(
            classify("commit (amend): msg"),
            (UndoKind::Amend, "msg".into())
        );
        assert_eq!(
            classify("merge feature: Fast-forward"),
            (UndoKind::Merge, "feature".into())
        );
        assert_eq!(
            classify("rebase (finish): refs/heads/x onto abc"),
            (UndoKind::Rebase, "refs/heads/x onto abc".into())
        );
        assert_eq!(
            classify("pull: Fast-forward"),
            (UndoKind::Pull, "Fast-forward".into())
        );
    }
}
