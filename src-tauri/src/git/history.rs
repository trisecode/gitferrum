//! A file's history (following renames) and blame.

use crate::error::AppError;
use crate::git::operation::git;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FileCommit {
    pub oid: String,
    pub short_oid: String,
    pub subject: String,
    pub author_name: String,
    pub author_email: String,
    pub timestamp: i64,
    /// One-letter change: A, M, D, R, C (or "" when git lists none, as for merges).
    pub status: String,
    /// The file's path in this commit.
    pub path: String,
    /// Its path before, for renames and copies.
    pub old_path: Option<String>,
}

fn run(repo: &Path, args: &[&str]) -> Result<String, AppError> {
    let o = git(repo, args)?;
    if !o.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&o.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}

/// Parse `git log --format=%x1e<fields %x1f-separated> --name-status -z`.
pub fn parse_file_log(output: &str, path: &str) -> Vec<FileCommit> {
    let mut current_path = path.to_string();
    let mut commits = Vec::new();
    for record in output.split('\x1e').filter(|r| !r.is_empty()) {
        let (header, rest) = record.split_once('\0').unwrap_or((record, ""));
        let f: Vec<&str> = header.split('\x1f').collect();
        if f.len() < 6 {
            continue;
        }
        let tokens: Vec<&str> = rest
            .trim_start_matches('\n')
            .split('\0')
            .filter(|t| !t.is_empty())
            .collect();
        let status = tokens
            .first()
            .map(|s| s.chars().next().unwrap_or('M').to_string())
            .unwrap_or_default();
        let (file, old) = match (status.as_str(), tokens.as_slice()) {
            ("R" | "C", [_, old, new, ..]) => (new.to_string(), Some(old.to_string())),
            (_, [_, p, ..]) => (p.to_string(), None),
            _ => (current_path.clone(), None),
        };
        // Older commits see the file under its name before the rename.
        current_path = old.clone().unwrap_or_else(|| file.clone());
        commits.push(FileCommit {
            oid: f[0].to_string(),
            short_oid: f[1].to_string(),
            author_name: f[2].to_string(),
            author_email: f[3].to_string(),
            timestamp: f[4].parse().unwrap_or(0),
            subject: f[5].to_string(),
            status,
            path: file,
            old_path: old,
        });
    }
    commits
}

/// Commits that touched `path`, newest first, following renames.
pub fn file_history(repo: &Path, path: &str, limit: usize) -> Result<Vec<FileCommit>, AppError> {
    let n = limit.to_string();
    let out = run(
        repo,
        &[
            "log",
            "--follow",
            "-M",
            "--format=%x1e%H%x1f%h%x1f%an%x1f%ae%x1f%at%x1f%s",
            "--name-status",
            "-z",
            "-n",
            &n,
            "--",
            path,
        ],
    )?;
    Ok(parse_file_log(&out, path))
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BlameCommit {
    pub oid: String,
    pub short_oid: String,
    pub author_name: String,
    pub timestamp: i64,
    pub summary: String,
    /// Lines not committed yet.
    pub uncommitted: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BlameLine {
    /// Index into `BlameResult::commits`.
    pub commit: usize,
    pub line_no: u32,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct BlameResult {
    pub path: String,
    pub commits: Vec<BlameCommit>,
    pub lines: Vec<BlameLine>,
}

/// Parse `git blame --porcelain`. Commit details come once, on the first
/// line from each commit; later lines only carry the header.
pub fn parse_blame(output: &str, path: &str) -> BlameResult {
    let mut commits: Vec<BlameCommit> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut lines = Vec::new();
    let mut current: Option<usize> = None;
    let mut line_no = 0u32;

    for line in output.split('\n') {
        if let Some(content) = line.strip_prefix('\t') {
            if let Some(c) = current {
                lines.push(BlameLine {
                    commit: c,
                    line_no,
                    content: content.trim_end_matches('\r').to_string(),
                });
            }
            continue;
        }
        let mut parts = line.split(' ');
        let first = parts.next().unwrap_or("");
        if first.len() == 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            let final_line = parts.nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            line_no = final_line;
            let idx = *index.entry(first.to_string()).or_insert_with(|| {
                commits.push(BlameCommit {
                    oid: first.to_string(),
                    short_oid: first[..7].to_string(),
                    author_name: String::new(),
                    timestamp: 0,
                    summary: String::new(),
                    uncommitted: first.bytes().all(|b| b == b'0'),
                });
                commits.len() - 1
            });
            current = Some(idx);
            continue;
        }
        let Some(c) = current else { continue };
        if let Some(v) = line.strip_prefix("author ") {
            commits[c].author_name = v.to_string();
        } else if let Some(v) = line.strip_prefix("author-time ") {
            commits[c].timestamp = v.parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("summary ") {
            commits[c].summary = v.to_string();
        }
    }
    BlameResult {
        path: path.to_string(),
        commits,
        lines,
    }
}

/// Who last changed each line of `path`, at `rev` or in the working tree.
pub fn blame(repo: &Path, path: &str, rev: Option<&str>) -> Result<BlameResult, AppError> {
    let mut args = vec!["blame", "--porcelain", "-w"];
    if let Some(r) = rev {
        args.push(r);
    }
    args.extend(["--", path]);
    Ok(parse_blame(&run(repo, &args)?, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn history_follows_renames() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "one\n", "add a");
        commit_file(r, "other.txt", "x\n", "unrelated");
        git_run(r, &["mv", "a.txt", "b c.txt"]);
        git_run(r, &["commit", "-q", "-m", "rename"]);
        commit_file(r, "b c.txt", "one\ntwo\n", "edit");

        let h = file_history(r, "b c.txt", 100).unwrap();
        let subjects: Vec<_> = h.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["edit", "rename", "add a"]);
        assert_eq!((h[0].status.as_str(), h[0].path.as_str()), ("M", "b c.txt"));
        assert_eq!(h[1].status, "R");
        assert_eq!(h[1].old_path.as_deref(), Some("a.txt"));
        assert_eq!((h[2].status.as_str(), h[2].path.as_str()), ("A", "a.txt"));
        assert_eq!(file_history(r, "b c.txt", 1).unwrap().len(), 1);
    }

    #[test]
    fn blame_attributes_lines_and_uncommitted_changes() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "f.txt", "a\nb\n", "first");
        commit_file(r, "f.txt", "a\nB\nc\n", "second");
        std::fs::write(r.join("f.txt"), "a\nB\nc\nlocal\n").unwrap();

        let b = blame(r, "f.txt", None).unwrap();
        let by_line: Vec<(String, &str)> = b
            .lines
            .iter()
            .map(|l| (l.content.clone(), b.commits[l.commit].summary.as_str()))
            .collect();
        assert_eq!(by_line[0], ("a".into(), "first"));
        assert_eq!(by_line[1], ("B".into(), "second"));
        assert_eq!(by_line[2], ("c".into(), "second"));
        assert!(b.commits[b.lines[3].commit].uncommitted);
        assert_eq!(
            b.lines.iter().map(|l| l.line_no).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );

        let at_first = blame(r, "f.txt", Some("HEAD~1")).unwrap();
        assert_eq!(at_first.lines.len(), 2);
        assert_eq!(at_first.commits.len(), 1);
        assert_eq!(at_first.commits[0].author_name, "Test User");
    }
}
