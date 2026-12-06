//! Cleaning up local branches: those already merged into a base branch, and
//! those whose upstream is gone (deleted on the server after a pull request,
//! often squash-merged, which a merge check cannot see). Deleted branches can
//! be restored where they were.

use crate::error::AppError;
use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Output};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StaleBranch {
    pub name: String,
    pub oid: String,
    /// Its upstream ("origin/feat"), if it had one.
    pub upstream: Option<String>,
    /// Its tracking configuration (branch.<name>.remote / .merge), so a
    /// restore puts it back even when the remote branch is gone.
    pub remote: Option<String>,
    pub merge: Option<String>,
    /// Its commits are all in the base branch.
    pub merged: bool,
    /// It had an upstream that no longer exists.
    pub gone: bool,
    pub timestamp: i64,
    pub subject: String,
}

/// A deleted branch, with what it takes to put it back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeletedBranch {
    pub name: String,
    pub oid: String,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub merge: Option<String>,
}

fn git(repo: &Path, args: &[&str]) -> Result<Output, AppError> {
    Ok(Command::new("git")
        .current_dir(repo)
        .args(["--no-optional-locks"])
        .args(args)
        .output()?)
}

fn ok(out: Output) -> Result<String, AppError> {
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

/// Local branches merged into `base` or whose upstream is gone, newest
/// first. Leaves out `base`, the current branch and any branch checked out
/// in a worktree.
pub fn stale(repo: &Path, base: &str) -> Result<Vec<StaleBranch>, AppError> {
    if base.is_empty() || base.starts_with('-') {
        return Err(AppError::Other("Invalid base branch".into()));
    }
    let merged: HashSet<String> = ok(git(
        repo,
        &[
            "for-each-ref",
            &format!("--merged={base}"),
            "--format=%(refname:short)",
            "refs/heads",
        ],
    )?)?
    .lines()
    .map(str::to_string)
    .collect();
    let remotes: HashSet<String> = ok(git(
        repo,
        &["for-each-ref", "--format=%(refname)", "refs/remotes"],
    )?)?
    .lines()
    .map(str::to_string)
    .collect();
    let base_name = base.strip_prefix("refs/heads/").unwrap_or(base);
    let list = ok(git(
        repo,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:short)%00%(objectname)%00%(upstream)%00%(upstream:short)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(committerdate:unix)%00%(HEAD)%00%(worktreepath)%00%(subject)",
            "refs/heads",
        ],
    )?)?;
    let mut out = Vec::new();
    for line in list.lines() {
        let f: Vec<&str> = line.splitn(10, '\0').collect();
        let [name, oid, upstream_ref, upstream, remote, merge, ts, head, worktree, subject] = f[..]
        else {
            continue;
        };
        if name == base_name || head == "*" || !worktree.is_empty() {
            continue;
        }
        // An upstream on a remote that is no longer there; a branch
        // tracking another local branch is never "gone".
        let gone = upstream_ref.starts_with("refs/remotes/") && !remotes.contains(upstream_ref);
        let is_merged = merged.contains(name);
        if !gone && !is_merged {
            continue;
        }
        out.push(StaleBranch {
            name: name.to_string(),
            oid: oid.to_string(),
            upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
            remote: (!remote.is_empty()).then(|| remote.to_string()),
            merge: (!merge.is_empty()).then(|| merge.to_string()),
            merged: is_merged,
            gone,
            timestamp: ts.parse().unwrap_or(0),
            subject: subject.to_string(),
        });
    }
    Ok(out)
}

/// Delete the branches, each only if it still points where the list said.
/// Returns the ones deleted; stops at the first that fails.
pub fn delete(repo: &Path, branches: &[DeletedBranch]) -> Result<Vec<DeletedBranch>, AppError> {
    let mut done = Vec::new();
    for b in branches {
        if b.name.is_empty() || b.name.starts_with('-') {
            return Err(AppError::Other("Invalid branch name".into()));
        }
        let now = git(
            repo,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{}", b.name),
            ],
        )?;
        if String::from_utf8_lossy(&now.stdout).trim() != b.oid {
            return Err(AppError::Other(format!(
                "{} changed since the list was made. Refresh and try again.",
                b.name
            )));
        }
        ok(git(repo, &["branch", "-D", "--", &b.name])?)?;
        done.push(b.clone());
    }
    Ok(done)
}

/// Put deleted branches back where they were, tracking what they tracked.
pub fn restore(repo: &Path, branches: &[DeletedBranch]) -> Result<(), AppError> {
    for b in branches {
        if b.name.starts_with('-') {
            return Err(AppError::Other("Invalid branch name".into()));
        }
        ok(git(repo, &["branch", "--", &b.name, &b.oid])?)?;
        if let (Some(remote), Some(merge)) = (&b.remote, &b.merge) {
            ok(git(
                repo,
                &["config", &format!("branch.{}.remote", b.name), remote],
            )?)?;
            ok(git(
                repo,
                &["config", &format!("branch.{}.merge", b.name), merge],
            )?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    fn names(v: &[StaleBranch]) -> Vec<&str> {
        v.iter().map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn finds_merged_and_gone_branches_deletes_and_restores_them() {
        let origin = new_repo();
        commit_file(origin.path(), "a.txt", "a\n", "base");
        let tmp = tempfile::tempdir().unwrap();
        let r = &tmp.path().join("clone");
        run(
            tmp.path(),
            &["clone", "-q", origin.path().to_str().unwrap(), "clone"],
        );
        run(r, &["config", "user.name", "T"]);
        run(r, &["config", "user.email", "t@t"]);
        run(r, &["config", "commit.gpgsign", "false"]);

        // merged: its commit is in main.
        run(r, &["switch", "-q", "-c", "merged"]);
        commit_file(r, "m.txt", "m\n", "merged work");
        run(r, &["switch", "-q", "main"]);
        run(r, &["merge", "-q", "--ff-only", "merged"]);
        // squashed: pushed, then its remote branch deleted (as after a
        // squash-merged pull request); never merged here.
        run(r, &["switch", "-q", "-c", "squashed"]);
        commit_file(r, "s.txt", "s\n", "squashed work");
        run(r, &["push", "-q", "-u", "origin", "squashed"]);
        run(origin.path(), &["branch", "-D", "squashed"]);
        run(r, &["fetch", "-q", "--prune"]);
        // open: not merged, upstream still there.
        run(r, &["switch", "-q", "-c", "open"]);
        commit_file(r, "o.txt", "o\n", "open work");
        run(r, &["push", "-q", "-u", "origin", "open"]);
        // current: merged, but checked out.
        run(r, &["switch", "-q", "-c", "current", "main"]);

        let list = stale(r, "main").unwrap();
        let mut found = names(&list);
        found.sort();
        assert_eq!(found, ["merged", "squashed"]);
        let squashed = list.iter().find(|b| b.name == "squashed").unwrap();
        assert!(squashed.gone && !squashed.merged);
        assert_eq!(squashed.upstream.as_deref(), Some("origin/squashed"));
        let merged = list.iter().find(|b| b.name == "merged").unwrap();
        assert!(merged.merged && !merged.gone);

        let chosen: Vec<DeletedBranch> = list
            .iter()
            .map(|b| DeletedBranch {
                name: b.name.clone(),
                oid: b.oid.clone(),
                remote: b.remote.clone(),
                merge: b.merge.clone(),
            })
            .collect();
        let deleted = delete(r, &chosen).unwrap();
        assert_eq!(deleted.len(), 2);
        assert!(stale(r, "main").unwrap().is_empty());
        assert!(run(r, &["branch", "--list", "squashed"]).is_empty());

        restore(r, &deleted).unwrap();
        assert_eq!(
            run(r, &["rev-parse", "squashed"]),
            squashed.oid,
            "restored where it was"
        );
        let mut again = names(&stale(r, "main").unwrap())
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        again.sort();
        assert_eq!(again, ["merged", "squashed"]);
    }

    #[test]
    fn refuses_a_branch_that_moved_since_the_list() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "a\n", "base");
        run(r, &["branch", "done"]);
        let list = stale(r, "main").unwrap();
        assert_eq!(names(&list), ["done"]);
        run(r, &["switch", "-q", "done"]);
        commit_file(r, "b.txt", "b\n", "more");
        run(r, &["switch", "-q", "main"]);
        let stale_entry = DeletedBranch {
            name: "done".into(),
            oid: list[0].oid.clone(),
            remote: None,
            merge: None,
        };
        assert!(delete(r, &[stale_entry]).is_err());
        assert!(!run(r, &["branch", "--list", "done"]).is_empty());
        assert!(stale(r, "--x").is_err());
    }
}
