//! Fixing an older commit: the staged changes become a `fixup!` commit
//! aimed at it, and an autosquash rebase folds every such commit into its
//! target (`git rebase -i --autosquash`, its todo list taken as git writes
//! it).

use crate::error::AppError;
use crate::git::operation::{current_operation, git, git_ok, outcome, stderr_or, RepoOperation};
use crate::types::PullResult;
use std::path::Path;
use std::process::Command;

/// How far back a pending fixup is looked for.
const SCAN: usize = 300;

/// A `fixup!` / `squash!` / `amend!` commit on the current branch and the
/// commit it would be folded into.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PendingFixup {
    pub oid: String,
    pub subject: String,
    pub target: String,
    pub target_subject: String,
}

/// What fixing up `target` would mean.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FixupInfo {
    /// It is on the current branch (an ancestor of HEAD).
    pub on_branch: bool,
    /// It is already in the upstream: rewriting it needs a force push.
    pub pushed: bool,
    /// A merge commit lies between it and HEAD: autosquash would flatten it.
    pub merges: bool,
}

fn succeeds(repo: &Path, args: &[&str]) -> Result<bool, AppError> {
    Ok(git(repo, args)?.status.success())
}

fn commit_of(repo: &Path, rev: &str) -> Result<String, AppError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(AppError::Other("Invalid commit".into()));
    }
    Ok(git_ok(
        repo,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )
    .map_err(|_| AppError::Other("Invalid commit".into()))?
    .trim()
    .to_string())
}

fn has_merges(repo: &Path, from: &str) -> Result<bool, AppError> {
    Ok(
        !git_ok(repo, &["rev-list", "--merges", &format!("{from}..HEAD")])?
            .trim()
            .is_empty(),
    )
}

pub fn info(repo: &Path, target: &str) -> Result<FixupInfo, AppError> {
    let oid = commit_of(repo, target)?;
    let on_branch = succeeds(repo, &["merge-base", "--is-ancestor", &oid, "HEAD"])?;
    let pushed = succeeds(repo, &["merge-base", "--is-ancestor", &oid, "@{upstream}"])?;
    Ok(FixupInfo {
        on_branch,
        pushed,
        merges: on_branch && has_merges(repo, &oid)?,
    })
}

/// The subject a fixup commit points at, without its `fixup! ` prefixes.
fn aimed_at(subject: &str) -> Option<&str> {
    let mut rest = subject;
    let mut found = false;
    while let Some(r) = ["fixup! ", "squash! ", "amend! "]
        .iter()
        .find_map(|p| rest.strip_prefix(p))
    {
        rest = r;
        found = true;
    }
    found.then_some(rest)
}

/// The commits of HEAD's first-parent line, newest first, as git's
/// autosquash sees them, up to the first merge.
fn line(repo: &Path) -> Result<Vec<(String, String, bool)>, AppError> {
    let out = git(
        repo,
        &[
            "log",
            "--first-parent",
            &format!("-n{SCAN}"),
            "--format=%H%x00%P%x00%s",
            "HEAD",
        ],
    )?;
    if !out.status.success() {
        // An empty repository has no history yet.
        return Ok(vec![]);
    }
    let mut commits = Vec::new();
    for l in String::from_utf8_lossy(&out.stdout).lines() {
        let mut p = l.splitn(3, '\0');
        let (Some(oid), Some(parents), Some(subject)) = (p.next(), p.next(), p.next()) else {
            continue;
        };
        let parents = parents.split(' ').filter(|s| !s.is_empty()).count();
        if parents > 1 {
            break;
        }
        commits.push((oid.to_string(), subject.to_string(), parents == 0));
    }
    Ok(commits)
}

/// Pending fixups on the current branch, newest first, each with the commit
/// git would fold it into (as autosquash matches: the subject, or a commit
/// id it starts with, or a subject it starts with).
pub fn pending(repo: &Path) -> Result<Vec<PendingFixup>, AppError> {
    let commits = line(repo)?;
    let mut out = Vec::new();
    for (i, (oid, subject, _)) in commits.iter().enumerate() {
        let Some(aim) = aimed_at(subject) else {
            continue;
        };
        let older = &commits[i + 1..];
        let target = older
            .iter()
            .find(|(_, s, _)| s == aim)
            .or_else(|| {
                (aim.len() >= 4 && !aim.contains(' '))
                    .then(|| older.iter().find(|(o, _, _)| o.starts_with(aim)))
                    .flatten()
            })
            .or_else(|| older.iter().find(|(_, s, _)| s.starts_with(aim)));
        if let Some((t, ts, _)) = target {
            out.push(PendingFixup {
                oid: oid.clone(),
                subject: subject.clone(),
                target: t.clone(),
                target_subject: ts.clone(),
            });
        }
    }
    Ok(out)
}

/// Fold every pending fixup into its commit.
pub fn autosquash(repo: &Path) -> Result<PullResult, AppError> {
    if current_operation(repo) != RepoOperation::Normal {
        return Err(AppError::Other("operation-in-progress".into()));
    }
    let fixups = pending(repo)?;
    if fixups.is_empty() {
        return Err(AppError::Other("no-fixups".into()));
    }
    // Rebase from the parent of the oldest commit aimed at.
    let commits = line(repo)?;
    let oldest = commits
        .iter()
        .rposition(|(o, _, _)| fixups.iter().any(|f| &f.target == o))
        .expect("targets come from this line");
    let (oldest_oid, _, root) = &commits[oldest];
    let base = format!("{oldest_oid}~1");
    let mut args = vec!["rebase", "-i", "--autosquash", "--autostash"];
    if *root {
        args.push("--root");
    } else {
        args.push(&base);
    }
    let out = Command::new("git")
        .current_dir(repo)
        .args(&args)
        // Take the todo list autosquash prepared, and squash! messages as
        // git combines them.
        .env("GIT_SEQUENCE_EDITOR", "true")
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()?;
    outcome(repo, out, "Fixups applied")
}

/// Commit the staged changes as a fixup of `target`, and with `apply` fold
/// it in right away. Returns the new commit's id when not applied.
pub fn fixup(repo: &Path, target: &str, apply: bool) -> Result<PullResult, AppError> {
    if current_operation(repo) != RepoOperation::Normal {
        return Err(AppError::Other("operation-in-progress".into()));
    }
    let oid = commit_of(repo, target)?;
    let i = info(repo, &oid)?;
    if !i.on_branch {
        return Err(AppError::Other("not-on-branch".into()));
    }
    if apply && i.merges {
        return Err(AppError::Other("merges-in-range".into()));
    }
    if succeeds(repo, &["diff", "--cached", "--quiet"])? {
        return Err(AppError::Other("nothing-staged".into()));
    }
    let out = git(repo, &["commit", "-q", &format!("--fixup={oid}")])?;
    if !out.status.success() {
        return Err(AppError::Git(stderr_or(&out, "Could not commit")));
    }
    if apply {
        return autosquash(repo);
    }
    Ok(PullResult {
        success: true,
        message: "Fixup commit created".into(),
        has_conflicts: false,
        conflict_files: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    fn log(r: &Path) -> Vec<String> {
        run(r, &["log", "--format=%s"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn fixes_an_older_commit_in_one_step() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "base");
        commit_file(r, "b.txt", "b\n", "add b");
        commit_file(r, "c.txt", "c\n", "add c");
        let target = run(r, &["rev-parse", "HEAD~1"]);
        // Unstaged work is left alone.
        std::fs::write(r.join("c.txt"), "c changed\n").unwrap();
        std::fs::write(r.join("b.txt"), "b fixed\n").unwrap();
        run(r, &["add", "b.txt"]);

        let res = fixup(r, &target, true).unwrap();
        assert!(res.success, "{res:?}");
        assert_eq!(log(r), ["add c", "add b", "base"]);
        assert_eq!(run(r, &["show", "HEAD~1:b.txt"]), "b fixed");
        assert_eq!(run(r, &["status", "--porcelain"]), "M c.txt");
        assert!(pending(r).unwrap().is_empty());
    }

    #[test]
    fn lists_pending_fixups_and_applies_them_later() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "first");
        commit_file(r, "b.txt", "b\n", "second");
        commit_file(r, "c.txt", "c\n", "third");
        let first = run(r, &["rev-parse", "HEAD~2"]);
        std::fs::write(r.join("a.txt"), "a fixed\n").unwrap();
        run(r, &["add", "a.txt"]);
        let res = fixup(r, &first, false).unwrap();
        assert!(res.success);
        std::fs::write(r.join("b.txt"), "b fixed\n").unwrap();
        run(r, &["add", "b.txt"]);
        run(r, &["commit", "-q", "--fixup=HEAD~2"]);

        let p = pending(r).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].target_subject, "second");
        assert_eq!(p[1].target, first);
        assert_eq!(aimed_at("fixup! fixup! x"), Some("x"));
        assert_eq!(aimed_at("x"), None);

        // The root commit was aimed at: the rebase starts from the root.
        assert!(autosquash(r).unwrap().success);
        assert_eq!(log(r), ["third", "second", "first"]);
        assert_eq!(run(r, &["show", "HEAD~2:a.txt"]), "a fixed");
        assert_eq!(run(r, &["show", "HEAD~1:b.txt"]), "b fixed");
        assert!(autosquash(r).is_err(), "nothing left");
    }

    #[test]
    fn refuses_what_it_cannot_fix() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "base");
        run(r, &["switch", "-q", "-c", "side"]);
        commit_file(r, "s.txt", "s\n", "side");
        run(r, &["switch", "-q", "main"]);
        commit_file(r, "b.txt", "b\n", "main");

        let err = |e: AppError| e.to_string();
        // Nothing staged.
        assert!(err(fixup(r, "HEAD~1", true).unwrap_err()).contains("nothing-staged"));
        // Not on this branch.
        std::fs::write(r.join("b.txt"), "b2\n").unwrap();
        run(r, &["add", "b.txt"]);
        assert!(err(fixup(r, "side", true).unwrap_err()).contains("not-on-branch"));
        assert!(fixup(r, "--x", true).is_err());

        let i = info(r, "HEAD~1").unwrap();
        assert!(i.on_branch && !i.pushed && !i.merges);
        run(r, &["stash", "-q"]);
        run(r, &["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
        run(r, &["stash", "pop", "-q"]);
        run(r, &["add", "b.txt"]);
        assert!(info(r, "HEAD~2").unwrap().merges);
        assert!(err(fixup(r, "HEAD~2", true).unwrap_err()).contains("merges-in-range"));
    }
}
