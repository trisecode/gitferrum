use crate::error::AppError;
use crate::types::{FileStatus, RepoStatus, StatusEntry};
use std::path::Path;
use std::process::Command;

/// Get the current repository status using git CLI.
///
/// Uses `git status --porcelain=v1 -z`: NUL-separated, so paths with spaces,
/// quotes or non-ASCII characters arrive verbatim, and renames carry their
/// original path as a separate field.
pub fn get_status(repo_path: &Path) -> Result<RepoStatus, AppError> {
    let branch = get_current_branch(repo_path)?;
    let (ahead, behind) = get_ahead_behind(repo_path)?;

    let output = Command::new("git")
        .current_dir(repo_path)
        // Read in the background on every refresh: without the optional
        // index lock, so it never makes a command the user runs meanwhile
        // (checkout, commit, bisect reset…) fail on "index.lock exists".
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
        ])
        .output()?;

    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    let mut status = parse_porcelain_z(&String::from_utf8_lossy(&output.stdout));
    status.branch = branch;
    status.ahead = ahead;
    status.behind = behind;
    Ok(status)
}

fn parse_porcelain_z(text: &str) -> RepoStatus {
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut conflicted = Vec::new();

    let mut fields = text.split('\0').filter(|f| !f.is_empty());
    while let Some(entry) = fields.next() {
        let bytes = entry.as_bytes();
        if bytes.len() < 4 {
            continue;
        }
        let (x, y) = (bytes[0], bytes[1]);
        let path = entry[3..].to_string();

        // Renames/copies are followed by their source path in the next field.
        let old_path = if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            fields.next().map(|s| s.to_string())
        } else {
            None
        };

        match (x, y) {
            (b'?', b'?') => untracked.push(path),
            (b'!', b'!') => {}
            // Unmerged: both modified, both added, deleted by one side, ...
            (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => conflicted.push(path),
            _ => {
                if let Some(s) = index_status(x) {
                    staged.push(StatusEntry {
                        path: path.clone(),
                        status: s,
                        old_path: if matches!(x, b'R' | b'C') {
                            old_path.clone()
                        } else {
                            None
                        },
                    });
                }
                if let Some(s) = worktree_status(y) {
                    unstaged.push(StatusEntry {
                        path,
                        status: s,
                        old_path: if matches!(y, b'R' | b'C') {
                            old_path
                        } else {
                            None
                        },
                    });
                }
            }
        }
    }

    RepoStatus {
        staged,
        unstaged,
        untracked,
        conflicted,
        branch: None,
        ahead: 0,
        behind: 0,
    }
}

fn index_status(x: u8) -> Option<FileStatus> {
    match x {
        b'A' => Some(FileStatus::Added),
        b'M' | b'T' => Some(FileStatus::Modified),
        b'D' => Some(FileStatus::Deleted),
        b'R' => Some(FileStatus::Renamed),
        b'C' => Some(FileStatus::Copied),
        _ => None,
    }
}

fn worktree_status(y: u8) -> Option<FileStatus> {
    match y {
        b'M' | b'T' => Some(FileStatus::Modified),
        b'D' => Some(FileStatus::Deleted),
        // " A": added with --intent-to-add
        b'A' => Some(FileStatus::Added),
        b'R' => Some(FileStatus::Renamed),
        _ => None,
    }
}

fn get_current_branch(repo_path: &Path) -> Result<Option<String>, AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()?;

    if output.status.success() {
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if branch == "HEAD" {
            Ok(None) // Detached HEAD
        } else {
            Ok(Some(branch))
        }
    } else {
        Ok(None)
    }
}

fn get_ahead_behind(repo_path: &Path) -> Result<(u32, u32), AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["rev-list", "--left-right", "--count", "HEAD...@{u}"])
        .output()?;

    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let parts: Vec<&str> = text.split_whitespace().collect();
        if parts.len() == 2 {
            let ahead = parts[0].parse().unwrap_or(0);
            let behind = parts[1].parse().unwrap_or(0);
            return Ok((ahead, behind));
        }
    }

    Ok((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_path() -> PathBuf {
        crate::test_support::fixture_repo().to_path_buf()
    }

    #[test]
    fn test_get_status_returns_current_branch() {
        let path = fixture_path();
        let status = get_status(&path).unwrap();
        assert_eq!(status.branch, Some("main".to_string()));
    }

    #[test]
    fn test_get_status_detects_unstaged_changes() {
        let path = fixture_path();
        let status = get_status(&path).unwrap();

        // file1.txt was modified in the fixture
        assert!(
            status.unstaged.iter().any(|e| e.path == "file1.txt"),
            "Should detect modified file1.txt as unstaged"
        );
    }

    #[test]
    fn test_get_status_detects_untracked_files() {
        let path = fixture_path();
        let status = get_status(&path).unwrap();

        // unstaged.txt was created but not added
        assert!(
            status.untracked.contains(&"unstaged.txt".to_string()),
            "Should detect unstaged.txt as untracked"
        );
    }

    #[test]
    fn test_get_current_branch() {
        let path = fixture_path();
        let branch = get_current_branch(&path).unwrap();
        assert_eq!(branch, Some("main".to_string()));
    }

    #[test]
    fn test_parse_paths_with_spaces_and_unicode() {
        let st = parse_porcelain_z(" M dir with space/año.txt\0?? nuevo archivo.md\0");
        assert_eq!(st.unstaged[0].path, "dir with space/año.txt");
        assert_eq!(st.untracked, vec!["nuevo archivo.md".to_string()]);
    }

    #[test]
    fn test_parse_rename_keeps_both_paths() {
        let st = parse_porcelain_z("R  new name.txt\0old name.txt\0 M other.txt\0");
        assert_eq!(st.staged.len(), 1);
        assert_eq!(st.staged[0].path, "new name.txt");
        assert_eq!(st.staged[0].old_path.as_deref(), Some("old name.txt"));
        assert!(matches!(st.staged[0].status, FileStatus::Renamed));
        assert_eq!(st.unstaged[0].path, "other.txt");
    }

    #[test]
    fn test_parse_staged_and_unstaged_same_file() {
        let st = parse_porcelain_z("MM both.txt\0");
        assert_eq!(st.staged.len(), 1);
        assert_eq!(st.unstaged.len(), 1);
    }

    #[test]
    fn test_parse_conflicts_are_separate() {
        let st = parse_porcelain_z("UU a.txt\0AA b.txt\0DU c.txt\0M  d.txt\0");
        assert_eq!(st.conflicted, vec!["a.txt", "b.txt", "c.txt"]);
        assert_eq!(st.staged.len(), 1);
        assert!(st.unstaged.is_empty());
    }
}
