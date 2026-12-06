//! Stashes: save (all changes, untracked files too, or only some paths),
//! look inside, apply, pop, turn into a branch, drop.
//!
//! Every action on one stash takes its index and its commit: indexes shift
//! when a stash is added or dropped, so the commit is checked first.

use crate::error::AppError;
use crate::git::diff::get_diff;
use crate::types::DiffResult;
use serde::Serialize;
use std::path::Path;
use std::process::{Command, Output};

#[derive(Debug, Clone, Serialize)]
pub struct StashEntry {
    pub index: usize,
    pub oid: String,
    /// The message given, or git's "WIP" line with the commit it was made on.
    pub message: String,
    /// The branch it was made on.
    pub branch: Option<String>,
    pub timestamp: i64,
    /// Whether it holds untracked files.
    pub untracked: bool,
}

fn git(repo: &Path, args: &[&str]) -> Result<Output, AppError> {
    Ok(Command::new("git").current_dir(repo).args(args).output()?)
}

fn failed(out: &Output) -> AppError {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let msg = if err.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        err
    };
    AppError::Git(msg)
}

fn ok(out: Output) -> Result<String, AppError> {
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(failed(&out))
    }
}

/// "WIP on main: abc123 subject" / "On main: message" → (branch, message).
fn split_subject(subject: &str) -> (Option<String>, String) {
    let rest = subject
        .strip_prefix("WIP on ")
        .or_else(|| subject.strip_prefix("On "));
    match rest.and_then(|r| r.split_once(": ")) {
        Some((branch, msg)) if branch != "(no branch)" => {
            (Some(branch.to_string()), msg.to_string())
        }
        Some((_, msg)) => (None, msg.to_string()),
        None => (None, subject.to_string()),
    }
}

pub fn list(repo: &Path) -> Result<Vec<StashEntry>, AppError> {
    let out = ok(git(
        repo,
        &["stash", "list", "--format=%gd%x00%H%x00%P%x00%ct%x00%gs"],
    )?)?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(5, '\0');
            let index = p
                .next()?
                .strip_prefix("stash@{")?
                .strip_suffix('}')?
                .parse()
                .ok()?;
            let oid = p.next()?.to_string();
            // A third parent holds the untracked files.
            let untracked = p.next()?.split(' ').count() > 2;
            let timestamp = p.next()?.parse().unwrap_or(0);
            let (branch, message) = split_subject(p.next().unwrap_or(""));
            Some(StashEntry {
                index,
                oid,
                message,
                branch,
                timestamp,
                untracked,
            })
        })
        .collect())
}

/// `stash@{index}`, after checking it is still the stash the UI showed.
fn stash_ref(repo: &Path, index: usize, oid: &str) -> Result<String, AppError> {
    let name = format!("stash@{{{index}}}");
    let current = git(repo, &["rev-parse", "--verify", "-q", &name])?;
    if !current.status.success() || String::from_utf8_lossy(&current.stdout).trim() != oid {
        return Err(AppError::Other(
            "The stash list changed. Refresh and try again.".into(),
        ));
    }
    Ok(name)
}

pub struct SaveOptions<'a> {
    pub message: Option<&'a str>,
    pub include_untracked: bool,
    /// Only these files; all changes when empty.
    pub paths: &'a [String],
}

/// Save changes in a new stash. Errs when there is nothing to save.
pub fn save(repo: &Path, o: &SaveOptions) -> Result<(), AppError> {
    let mut args = vec!["stash", "push"];
    if o.include_untracked {
        args.push("--include-untracked");
    }
    let message = o.message.map(str::trim).filter(|m| !m.is_empty());
    if let Some(m) = message {
        args.extend(["-m", m]);
    }
    if !o.paths.is_empty() {
        args.push("--");
        args.extend(o.paths.iter().map(String::as_str));
    }
    let before = top(repo)?;
    ok(git(repo, &args)?)?;
    // git says "No local changes to save" (in the user's language) and
    // succeeds: tell by whether a stash was added.
    if top(repo)? == before {
        return Err(AppError::Other("No local changes to save".into()));
    }
    Ok(())
}

/// The newest stash's commit, if any.
fn top(repo: &Path) -> Result<Option<String>, AppError> {
    let out = git(repo, &["rev-parse", "--verify", "-q", "refs/stash"])?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()))
}

/// What the stash holds: its changes to tracked files (against the commit it
/// was made on), then its untracked files as added.
pub fn show(
    repo: &Path,
    index: usize,
    oid: &str,
    ignore_whitespace: bool,
) -> Result<DiffResult, AppError> {
    stash_ref(repo, index, oid)?;
    let mut diff = get_diff(
        repo,
        Some(&format!("{oid}^1")),
        Some(oid),
        ignore_whitespace,
    )?;
    let third = format!("{oid}^3");
    if git(repo, &["rev-parse", "--verify", "-q", &third])?
        .status
        .success()
    {
        let extra = get_diff(repo, Some(&third), None, ignore_whitespace)?;
        diff.stats.files_changed += extra.stats.files_changed;
        diff.stats.insertions += extra.stats.insertions;
        diff.stats.deletions += extra.stats.deletions;
        diff.files.extend(extra.files);
    }
    Ok(diff)
}

pub fn apply(repo: &Path, index: usize, oid: &str) -> Result<(), AppError> {
    let name = stash_ref(repo, index, oid)?;
    ok(git(repo, &["stash", "apply", &name])?).map(|_| ())
}

/// Apply and drop; on a conflict git keeps the stash.
pub fn pop(repo: &Path, index: usize, oid: &str) -> Result<(), AppError> {
    let name = stash_ref(repo, index, oid)?;
    ok(git(repo, &["stash", "pop", &name])?).map(|_| ())
}

pub fn drop(repo: &Path, index: usize, oid: &str) -> Result<(), AppError> {
    let name = stash_ref(repo, index, oid)?;
    ok(git(repo, &["stash", "drop", &name])?).map(|_| ())
}

/// A new branch at the commit the stash was made on, with the stash applied
/// there (and dropped). Works when applying it here would conflict.
pub fn branch(repo: &Path, index: usize, oid: &str, name: &str) -> Result<(), AppError> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('-') {
        return Err(AppError::Other("Invalid branch name".into()));
    }
    let stash = stash_ref(repo, index, oid)?;
    ok(git(repo, &["stash", "branch", name, &stash])?).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};
    use std::fs;

    fn changes(repo: &Path) {
        fs::write(repo.join("a.txt"), "one\nchanged\n").unwrap();
        fs::write(repo.join("b.txt"), "bee 2\n").unwrap();
        fs::write(repo.join("new.txt"), "fresh\n").unwrap();
    }

    fn setup() -> tempfile::TempDir {
        let tmp = new_repo();
        commit_file(tmp.path(), "a.txt", "one\n", "a");
        commit_file(tmp.path(), "b.txt", "bee\n", "b");
        tmp
    }

    #[test]
    fn saves_everything_with_a_message_and_shows_it() {
        let tmp = setup();
        let r = tmp.path();
        changes(r);
        save(
            r,
            &SaveOptions {
                message: Some("half done"),
                include_untracked: true,
                paths: &[],
            },
        )
        .unwrap();
        assert!(run(r, &["status", "--porcelain"]).trim().is_empty());

        let l = list(r).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].index, 0);
        assert_eq!(l[0].message, "half done");
        assert_eq!(l[0].branch.as_deref(), Some("main"));
        assert!(l[0].untracked);

        let d = show(r, 0, &l[0].oid, false).unwrap();
        let mut paths: Vec<_> = d.files.iter().map(|f| f.path.as_str()).collect();
        paths.sort();
        assert_eq!(paths, ["a.txt", "b.txt", "new.txt"]);
        assert_eq!(d.stats.files_changed, 3);

        pop(r, 0, &l[0].oid).unwrap();
        assert!(list(r).unwrap().is_empty());
        assert_eq!(fs::read_to_string(r.join("new.txt")).unwrap(), "fresh\n");
    }

    #[test]
    fn saves_only_the_given_files_and_leaves_untracked_out_by_default() {
        let tmp = setup();
        let r = tmp.path();
        changes(r);
        save(
            r,
            &SaveOptions {
                message: None,
                include_untracked: false,
                paths: &["a.txt".to_string()],
            },
        )
        .unwrap();
        let status = run(r, &["status", "--porcelain"]);
        assert!(!status.contains("a.txt"));
        assert!(status.contains("b.txt") && status.contains("new.txt"));
        let l = list(r).unwrap();
        assert!(!l[0].untracked);
        // git's own line: "WIP on main: <sha> b".
        assert!(l[0].message.ends_with(" b"));
        let d = show(r, 0, &l[0].oid, false).unwrap();
        assert_eq!(d.files.len(), 1);

        // Nothing left to save among tracked files of that path.
        let err = save(
            r,
            &SaveOptions {
                message: None,
                include_untracked: false,
                paths: &["a.txt".to_string()],
            },
        );
        assert!(err.is_err());
    }

    #[test]
    fn checks_the_stash_is_still_the_one_shown() {
        let tmp = setup();
        let r = tmp.path();
        changes(r);
        let opts = SaveOptions {
            message: Some("first"),
            include_untracked: false,
            paths: &[],
        };
        save(r, &opts).unwrap();
        let first = list(r).unwrap()[0].oid.clone();
        fs::write(r.join("a.txt"), "again\n").unwrap();
        save(
            r,
            &SaveOptions {
                message: Some("second"),
                ..opts
            },
        )
        .unwrap();

        // "first" is now stash@{1}: index 0 with its commit is refused.
        assert!(drop(r, 0, &first).is_err());
        assert_eq!(list(r).unwrap().len(), 2);
        drop(r, 1, &first).unwrap();
        let l = list(r).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].message, "second");
        apply(r, 0, &l[0].oid).unwrap();
        assert_eq!(list(r).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(r.join("a.txt")).unwrap(), "again\n");
    }

    #[test]
    fn turns_a_stash_into_a_branch() {
        let tmp = setup();
        let r = tmp.path();
        changes(r);
        save(
            r,
            &SaveOptions {
                message: Some("idea"),
                include_untracked: true,
                paths: &[],
            },
        )
        .unwrap();
        let oid = list(r).unwrap()[0].oid.clone();
        assert!(branch(r, 0, &oid, "--force").is_err());
        branch(r, 0, &oid, "idea-branch").unwrap();
        assert_eq!(run(r, &["branch", "--show-current"]).trim(), "idea-branch");
        assert!(list(r).unwrap().is_empty());
        assert!(r.join("new.txt").exists());
    }

    #[test]
    fn reads_git_subjects() {
        assert_eq!(
            split_subject("On main: my work"),
            (Some("main".into()), "my work".into())
        );
        assert_eq!(
            split_subject("WIP on feat/x: abc123 subject: with colon"),
            (Some("feat/x".into()), "abc123 subject: with colon".into())
        );
        assert_eq!(
            split_subject("WIP on (no branch): abc x"),
            (None, "abc x".into())
        );
    }
}
