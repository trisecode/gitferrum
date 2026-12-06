//! Whether merging two branches would conflict, found without touching the
//! working copy, the index or any ref: `git merge-tree --write-tree` (git
//! 2.38+) merges in memory and names the files that would conflict.

use crate::error::AppError;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MergeForecast {
    /// `theirs` is already in `ours`: nothing to merge.
    pub up_to_date: bool,
    /// `ours` is behind `theirs` only: a fast-forward, which cannot conflict.
    pub fast_forward: bool,
    /// Files that would conflict.
    pub conflicts: Vec<String>,
}

fn git(repo: &Path, args: &[&str]) -> Result<std::process::Output, AppError> {
    Ok(Command::new("git")
        .current_dir(repo)
        .args(["--no-optional-locks", "-c", "core.quotePath=false"])
        .args(args)
        .output()?)
}

fn commit_of(repo: &Path, rev: &str) -> Result<Option<String>, AppError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Ok(None);
    }
    let out = git(
        repo,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()))
}

fn is_ancestor(repo: &Path, a: &str, b: &str) -> Result<bool, AppError> {
    Ok(git(repo, &["merge-base", "--is-ancestor", a, b])?
        .status
        .success())
}

/// What merging `theirs` into `ours` would do. `None` when either is not a
/// commit, or this git cannot tell (older than 2.38).
pub fn forecast(repo: &Path, ours: &str, theirs: &str) -> Result<Option<MergeForecast>, AppError> {
    let (Some(o), Some(t)) = (commit_of(repo, ours)?, commit_of(repo, theirs)?) else {
        return Ok(None);
    };
    let mut f = MergeForecast {
        up_to_date: is_ancestor(repo, &t, &o)?,
        fast_forward: false,
        conflicts: vec![],
    };
    if f.up_to_date {
        return Ok(Some(f));
    }
    f.fast_forward = is_ancestor(repo, &o, &t)?;
    if f.fast_forward {
        return Ok(Some(f));
    }
    let out = git(
        repo,
        &[
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
            &o,
            &t,
        ],
    )?;
    match out.status.code() {
        Some(0) => Ok(Some(f)),
        // Conflicts: the tree's id, then each file once.
        Some(1) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut names: Vec<String> = text
                .split('\0')
                .skip(1)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            names.dedup();
            f.conflicts = names;
            Ok(Some(f))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn tells_conflicts_without_touching_anything() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n2\n3\n", "base");
        run(r, &["checkout", "-q", "-b", "feat"]);
        commit_file(r, "a.txt", "1\nF\n3\n", "feat a");
        std::fs::create_dir(r.join("dir")).unwrap();
        commit_file(r, "dir/new file.txt", "n\n", "feat new");
        run(r, &["checkout", "-q", "main"]);
        commit_file(r, "a.txt", "1\nM\n3\n", "main a");
        // Checking out main took the folder away with feat's file.
        std::fs::create_dir_all(r.join("dir")).unwrap();
        commit_file(r, "dir/new file.txt", "other\n", "main new");
        let head = run(r, &["rev-parse", "HEAD"]);

        let f = forecast(r, "main", "feat").unwrap().unwrap();
        assert!(!f.up_to_date && !f.fast_forward);
        assert_eq!(f.conflicts, ["a.txt", "dir/new file.txt"]);
        // Nothing changed: same HEAD, clean status, no merge in progress.
        assert_eq!(run(r, &["rev-parse", "HEAD"]), head);
        assert_eq!(run(r, &["status", "--porcelain"]), "");
        assert!(!r.join(".git/MERGE_HEAD").exists());
    }

    #[test]
    fn tells_clean_merges_fast_forwards_and_nothing_to_merge() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        run(r, &["checkout", "-q", "-b", "feat"]);
        commit_file(r, "b.txt", "b\n", "feat");
        run(r, &["checkout", "-q", "main"]);

        let ff = forecast(r, "main", "feat").unwrap().unwrap();
        assert!(ff.fast_forward && ff.conflicts.is_empty());
        let done = forecast(r, "feat", "main").unwrap().unwrap();
        assert!(done.up_to_date);

        commit_file(r, "c.txt", "c\n", "main c");
        let clean = forecast(r, "main", "feat").unwrap().unwrap();
        assert!(!clean.fast_forward && !clean.up_to_date && clean.conflicts.is_empty());

        assert_eq!(forecast(r, "main", "nope").unwrap(), None);
        assert_eq!(forecast(r, "main", "--output=x").unwrap(), None);
    }
}
