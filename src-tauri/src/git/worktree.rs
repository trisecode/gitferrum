//! Linked worktrees: several checkouts of one repository side by side.

use crate::error::AppError;
use crate::git::operation::git_ok;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Worktree {
    pub path: String,
    /// Commit checked out (None for a bare main repository).
    pub head: Option<String>,
    /// Short branch name, None when detached.
    pub branch: Option<String>,
    /// The repository's main working tree.
    pub is_main: bool,
    /// The worktree the app has open.
    pub is_current: bool,
    pub bare: bool,
    pub locked: bool,
    /// Its folder is gone; `git worktree prune` would drop it.
    pub prunable: bool,
}

/// `git worktree list --porcelain` → worktrees, the main one first.
pub fn parse_worktrees(porcelain: &str, current: &Path) -> Vec<Worktree> {
    let mut out = Vec::new();
    for block in porcelain.split("\n\n") {
        let mut wt = Worktree::default();
        for line in block.lines() {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "worktree" => wt.path = value.to_string(),
                "HEAD" => wt.head = Some(value.to_string()),
                "branch" => {
                    wt.branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string(),
                    )
                }
                "bare" => wt.bare = true,
                "locked" => wt.locked = true,
                "prunable" => wt.prunable = true,
                _ => {}
            }
        }
        if wt.path.is_empty() {
            continue;
        }
        wt.is_main = out.is_empty();
        wt.is_current = same_path(Path::new(&wt.path), current);
        out.push(wt);
    }
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    canon(a) == canon(b)
}

/// Root of the working tree `repo_path` is in.
fn toplevel(repo_path: &Path) -> PathBuf {
    git_ok(repo_path, &["rev-parse", "--show-toplevel"])
        .map(|s| PathBuf::from(s.trim()))
        .unwrap_or_else(|_| repo_path.to_path_buf())
}

pub fn list(repo_path: &Path) -> Result<Vec<Worktree>, AppError> {
    let out = git_ok(repo_path, &["worktree", "list", "--porcelain"])?;
    Ok(parse_worktrees(&out, &toplevel(repo_path)))
}

/// Adds a worktree at `path`. With `new_branch`, creates that branch at
/// `start` (HEAD when None); otherwise checks out `start` (a branch, or a
/// commit which leaves the worktree detached).
pub fn add(
    repo_path: &Path,
    path: &str,
    new_branch: Option<&str>,
    start: Option<&str>,
) -> Result<(), AppError> {
    if path.trim().is_empty() {
        return Err(AppError::Other("Choose a folder for the worktree".into()));
    }
    let mut args = vec!["worktree", "add"];
    if let Some(b) = new_branch.filter(|b| !b.trim().is_empty()) {
        args.extend(["-b", b]);
    }
    args.push("--");
    args.push(path);
    if let Some(s) = start.filter(|s| !s.is_empty()) {
        args.push(s);
    }
    git_ok(repo_path, &args).map(|_| ())
}

/// Removes a linked worktree; `force` also discards its changes.
pub fn remove(repo_path: &Path, path: &str, force: bool) -> Result<(), AppError> {
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.extend(["--", path]);
    git_ok(repo_path, &args).map(|_| ())
}

/// Forgets worktrees whose folders were deleted.
pub fn prune(repo_path: &Path) -> Result<(), AppError> {
    git_ok(repo_path, &["worktree", "prune"]).map(|_| ())
}

pub fn set_locked(repo_path: &Path, path: &str, locked: bool) -> Result<(), AppError> {
    let cmd = if locked { "lock" } else { "unlock" };
    git_ok(repo_path, &["worktree", cmd, "--", path]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn parses_porcelain() {
        let text = "worktree /r/main\nHEAD aaa\nbranch refs/heads/main\n\n\
                    worktree /r/feat\nHEAD bbb\nbranch refs/heads/feature/x\nlocked reason\n\n\
                    worktree /r/old\nHEAD ccc\ndetached\nprunable gitdir file points to non-existent location\n";
        let wts = parse_worktrees(text, Path::new("/r/feat"));
        assert_eq!(wts.len(), 3);
        assert!(wts[0].is_main && !wts[1].is_main);
        assert_eq!(wts[1].branch.as_deref(), Some("feature/x"));
        assert!(wts[1].locked && wts[1].is_current);
        assert_eq!(wts[2].branch, None);
        assert!(wts[2].prunable);
    }

    #[test]
    fn adds_lists_and_removes_worktrees() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        let side = tempfile::tempdir().unwrap();
        let wt_path = side.path().join("feat");
        let wt = wt_path.to_str().unwrap();

        add(r, wt, Some("feat"), None).unwrap();
        let wts = list(r).unwrap();
        assert_eq!(wts.len(), 2);
        assert!(wts[0].is_current && wts[0].is_main);
        assert_eq!(wts[1].branch.as_deref(), Some("feat"));
        assert_eq!(wts[1].head, wts[0].head);

        // Seen from inside the linked worktree, that one is current.
        let inside = list(&wt_path).unwrap();
        assert!(inside[1].is_current && !inside[0].is_current);

        // The branch is busy there: it cannot be checked out twice.
        assert!(add(
            r,
            side.path().join("again").to_str().unwrap(),
            None,
            Some("feat")
        )
        .is_err());

        std::fs::write(wt_path.join("a.txt"), "dirty\n").unwrap();
        assert!(remove(r, wt, false).is_err());
        remove(r, wt, true).unwrap();
        assert_eq!(list(r).unwrap().len(), 1);
        assert_eq!(run(r, &["branch", "--list", "feat"]), "feat");
    }

    #[test]
    fn detached_lock_and_prune() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        let head = run(r, &["rev-parse", "HEAD"]);
        let side = tempfile::tempdir().unwrap();
        let wt_path = side.path().join("detached");
        let wt = wt_path.to_str().unwrap();

        add(r, wt, None, Some(&head)).unwrap();
        let w = &list(r).unwrap()[1];
        assert_eq!(w.branch, None);
        assert_eq!(w.head.as_deref(), Some(head.as_str()));

        set_locked(r, wt, true).unwrap();
        assert!(list(r).unwrap()[1].locked);
        set_locked(r, wt, false).unwrap();

        std::fs::remove_dir_all(&wt_path).unwrap();
        assert!(list(r).unwrap()[1].prunable);
        prune(r).unwrap();
        assert_eq!(list(r).unwrap().len(), 1);
    }
}
