//! Git hooks that run on `git commit` and can stop it.

use crate::error::AppError;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The hooks `git commit` runs before it records the commit; any of them can refuse it.
const COMMIT_HOOKS: [&str; 3] = ["pre-commit", "prepare-commit-msg", "commit-msg"];

/// Where git looks for hooks: `core.hooksPath` when set, else `.git/hooks`.
fn hooks_dir(repo: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["rev-parse", "--git-path", "hooks"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let dir = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    Some(if dir.is_absolute() {
        dir
    } else {
        repo.join(dir)
    })
}

#[cfg(unix)]
fn runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn runnable(path: &Path) -> bool {
    path.is_file()
}

/// The commit hooks this repository would run, by name.
pub fn commit_hooks(repo: &Path) -> Vec<&'static str> {
    let Some(dir) = hooks_dir(repo) else {
        return vec![];
    };
    COMMIT_HOOKS
        .into_iter()
        .filter(|h| runnable(&dir.join(h)))
        .collect()
}

/// What a failed `git commit` reports. When the repository has commit hooks,
/// a [`AppError::Hook`] with everything they printed: hooks write to stdout
/// as much as to stderr, and git's own message alone would hide why.
pub fn commit_failure(repo: &Path, out: &Output) -> AppError {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if commit_hooks(repo).is_empty() {
        return AppError::Git(stderr);
    }
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let all = [stdout, stderr]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    AppError::Hook(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::actions::{amend_commit, commit_with};

    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(r)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "user.email", "t@t.io"]);
        git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(r.join("a.txt"), "1\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-q", "-m", "first"]);
        std::fs::write(r.join("a.txt"), "2\n").unwrap();
        git(&["add", "a.txt"]);
        tmp
    }

    #[cfg(unix)]
    fn hook(repo: &Path, name: &str, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = repo.join(".git/hooks").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn no_hooks_is_a_plain_git_error() {
        let tmp = repo();
        assert!(commit_hooks(tmp.path()).is_empty());
        // A sample hook is not run.
        assert!(tmp.path().join(".git/hooks").is_dir());
        assert!(commit_with(tmp.path(), "second", None, false).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn failing_hook_shows_everything_it_printed_and_can_be_skipped() {
        let tmp = repo();
        let r = tmp.path();
        hook(
            r,
            "pre-commit",
            "echo 'lint: 2 problems'\necho 'a.txt:1 bad' >&2\nexit 1",
        );
        assert_eq!(commit_hooks(r), vec!["pre-commit"]);

        let err = commit_with(r, "second", None, false).unwrap_err();
        let AppError::Hook(out) = &err else {
            panic!("{err:?}")
        };
        assert!(
            out.contains("lint: 2 problems") && out.contains("a.txt:1 bad"),
            "{out}"
        );
        assert!(err.to_string().starts_with("hook-failed: "));

        commit_with(r, "second", None, true).unwrap();
        hook(r, "pre-commit", "exit 0");
        hook(r, "commit-msg", "echo 'subject too short'\nexit 1");
        let err = amend_commit(r, "s", None, false).unwrap_err();
        assert!(matches!(&err, AppError::Hook(o) if o.contains("subject too short")));
        amend_commit(r, "s", None, true).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn follows_core_hooks_path() {
        let tmp = repo();
        let r = tmp.path();
        std::fs::create_dir(r.join("my-hooks")).unwrap();
        hook(r, "../../my-hooks/commit-msg", "exit 0");
        Command::new("git")
            .current_dir(r)
            .args(["config", "core.hooksPath", "my-hooks"])
            .output()
            .unwrap();
        assert_eq!(commit_hooks(r), vec!["commit-msg"]);
    }
}
