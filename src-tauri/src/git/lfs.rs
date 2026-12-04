//! Git LFS: large files kept outside the repository, as pointers in it.
//! Everything goes through the `git lfs` command, which may not be installed.

use crate::error::AppError;
use crate::git::operation::{git, git_ok};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct LfsFile {
    pub path: String,
    pub oid: String,
    /// The real content is in the working tree (not just the pointer).
    pub downloaded: bool,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct LfsStatus {
    /// `git lfs` is available.
    pub installed: bool,
    pub version: Option<String>,
    /// .gitattributes routes some files through LFS.
    pub enabled: bool,
    /// Patterns tracked with LFS (from .gitattributes).
    pub patterns: Vec<String>,
    pub files: Vec<LfsFile>,
}

/// Patterns with `filter=lfs` in a .gitattributes file.
pub fn parse_patterns(gitattributes: &str) -> Vec<String> {
    gitattributes
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let pattern = parts.next()?;
            parts
                .any(|a| a == "filter=lfs")
                .then(|| pattern.to_string())
        })
        .collect()
}

/// `git lfs ls-files --long`: `<oid> <*|-> <path>`.
pub fn parse_ls_files(text: &str) -> Vec<LfsFile> {
    text.lines()
        .filter_map(|l| {
            let (oid, rest) = l.split_once(' ')?;
            let (mark, path) = rest.split_once(' ')?;
            Some(LfsFile {
                path: path.to_string(),
                oid: oid.to_string(),
                downloaded: mark == "*",
            })
        })
        .collect()
}

pub fn version() -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["lfs", "version"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn status(repo_path: &Path) -> Result<LfsStatus, AppError> {
    let attrs = std::fs::read_to_string(repo_path.join(".gitattributes")).unwrap_or_default();
    let patterns = parse_patterns(&attrs);
    let version = version();
    let files = if version.is_some() && !patterns.is_empty() {
        git_ok(repo_path, &["lfs", "ls-files", "--long"])
            .map(|s| parse_ls_files(&s))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(LfsStatus {
        installed: version.is_some(),
        version,
        enabled: !patterns.is_empty(),
        patterns,
        files,
    })
}

fn lfs(repo_path: &Path, args: &[&str]) -> Result<(), AppError> {
    if version().is_none() {
        return Err(AppError::Other(
            "Git LFS is not installed (https://git-lfs.com)".into(),
        ));
    }
    let mut all = vec!["lfs"];
    all.extend_from_slice(args);
    git_ok(repo_path, &all).map(|_| ())
}

/// Sets up the LFS hooks and filters for this repository only.
pub fn install(repo_path: &Path) -> Result<(), AppError> {
    lfs(repo_path, &["install", "--local"])
}

/// Tracks a pattern and stages .gitattributes. Files already committed stay
/// as they are until re-added (or migrated).
pub fn track(repo_path: &Path, pattern: &str) -> Result<(), AppError> {
    if pattern.trim().is_empty() {
        return Err(AppError::Other("Enter a pattern, e.g. *.psd".into()));
    }
    lfs(repo_path, &["track", "--", pattern.trim()])?;
    git(repo_path, &["add", ".gitattributes"])?;
    Ok(())
}

pub fn untrack(repo_path: &Path, pattern: &str) -> Result<(), AppError> {
    lfs(repo_path, &["untrack", "--", pattern])?;
    git(repo_path, &["add", ".gitattributes"])?;
    Ok(())
}

/// Downloads LFS content for the current checkout.
pub fn pull(repo_path: &Path) -> Result<(), AppError> {
    lfs(repo_path, &["pull"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn parses_attributes_and_files() {
        let attrs = "# comment\n*.psd filter=lfs diff=lfs merge=lfs -text\n*.txt text\n\
                     assets/** filter=lfs diff=lfs merge=lfs -text\n";
        assert_eq!(parse_patterns(attrs), vec!["*.psd", "assets/**"]);
        let files = parse_ls_files(
            "4d7a2146e2d1a0e9a2b9f1e0c5d6c7b8a9f0e1d2c3b4a5f6e7d8c9b0a1f2e3d4 * art/logo.psd\n\
             0000 - big file.bin\n",
        );
        assert_eq!(files.len(), 2);
        assert!(files[0].downloaded && !files[1].downloaded);
        assert_eq!(files[1].path, "big file.bin");
    }

    #[test]
    fn status_without_lfs_patterns() {
        let tmp = new_repo();
        commit_file(tmp.path(), "a.txt", "1\n", "base");
        let st = status(tmp.path()).unwrap();
        assert!(!st.enabled && st.files.is_empty());
        assert_eq!(st.installed, version().is_some());
    }

    #[test]
    fn tracks_and_lists_files_when_installed() {
        if version().is_none() {
            eprintln!("git-lfs not installed: skipping");
            return;
        }
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        install(r).unwrap();
        track(r, "*.bin").unwrap();
        commit_file(r, "big.bin", "binary-ish\n", "add big");

        let st = status(r).unwrap();
        assert!(st.enabled);
        assert_eq!(st.patterns, vec!["*.bin"]);
        assert_eq!(st.files.len(), 1);
        assert_eq!(st.files[0].path, "big.bin");
        assert!(st.files[0].downloaded);
        // Stored as a pointer in git.
        assert!(run(r, &["cat-file", "-p", "HEAD:big.bin"]).starts_with("version https://git-lfs"));

        untrack(r, "*.bin").unwrap();
        assert!(!status(r).unwrap().enabled);
    }

    #[test]
    fn commands_fail_cleanly_without_lfs() {
        if version().is_some() {
            return;
        }
        let tmp = new_repo();
        let err = track(tmp.path(), "*.bin").unwrap_err().to_string();
        assert!(err.contains("not installed"), "{err}");
    }
}
