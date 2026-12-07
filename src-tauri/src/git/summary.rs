//! A repository at a glance, for the workspace overview: its branch, how far
//! it is from its upstream, and what is changed. Read without taking locks.

use crate::error::AppError;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct RepoSummary {
    /// None when HEAD is detached.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
    pub conflicted: u32,
    /// Last commit on HEAD (unix time and subject), none in an empty repository.
    pub last_commit: Option<i64>,
    pub subject: Option<String>,
}

fn parse_status(text: &str) -> RepoSummary {
    let mut s = RepoSummary::default();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            s.branch = (head != "(detached)").then(|| head.to_string());
        } else if let Some(up) = line.strip_prefix("# branch.upstream ") {
            s.upstream = Some(up.to_string());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for part in ab.split_whitespace() {
                if let Some(n) = part.strip_prefix('+') {
                    s.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix('-') {
                    s.behind = n.parse().unwrap_or(0);
                }
            }
        } else if line.starts_with("? ") {
            s.untracked += 1;
        } else if line.starts_with("u ") {
            s.conflicted += 1;
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            let xy: Vec<char> = line[2..].chars().take(2).collect();
            if xy.first().is_some_and(|c| *c != '.') {
                s.staged += 1;
            }
            if xy.get(1).is_some_and(|c| *c != '.') {
                s.unstaged += 1;
            }
        }
    }
    s
}

pub fn summary(repo: &Path) -> Result<RepoSummary, AppError> {
    if !repo.join(".git").exists() {
        return Err(AppError::Other("not-a-repo".into()));
    }
    let out = Command::new("git")
        .current_dir(repo)
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
        ])
        .output()?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let mut s = parse_status(&String::from_utf8_lossy(&out.stdout));
    let log = Command::new("git")
        .current_dir(repo)
        .args(["--no-optional-locks", "log", "-1", "--format=%ct%x00%s"])
        .output()?;
    if log.status.success() {
        let text = String::from_utf8_lossy(&log.stdout);
        if let Some((ts, subject)) = text.trim_end().split_once('\0') {
            s.last_commit = ts.parse().ok();
            s.subject = Some(subject.to_string());
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_branch_sync_and_changes() {
        let s = parse_status(
            "# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n\
             1 M. N... 100644 100644 100644 a a a.txt\n1 .M N... 100644 100644 100644 a a b.txt\n\
             1 MM N... 100644 100644 100644 a a c.txt\n2 R. N... 100644 100644 100644 a a R100 d.txt\te.txt\n\
             u UU N... 100644 100644 100644 100644 a a a f.txt\n? g.txt\n? h.txt\n",
        );
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.upstream.as_deref(), Some("origin/main"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!(
            (s.staged, s.unstaged, s.untracked, s.conflicted),
            (3, 2, 2, 1)
        );
        assert_eq!(parse_status("# branch.head (detached)\n").branch, None);
    }

    #[test]
    fn summarizes_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let git = |args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(p)
                .args(args)
                .status()
                .unwrap()
                .success());
        };
        git(&["init", "-q", "-b", "main"]);
        let empty = summary(p).unwrap();
        assert_eq!(empty.branch.as_deref(), Some("main"));
        assert_eq!(empty.last_commit, None);
        std::fs::write(p.join("a.txt"), "a\n").unwrap();
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@x.io",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "first",
        ]);
        std::fs::write(p.join("b.txt"), "b\n").unwrap();
        let s = summary(p).unwrap();
        assert_eq!(s.subject.as_deref(), Some("first"));
        assert!(s.last_commit.is_some());
        assert_eq!(s.untracked, 1);
        assert!(matches!(summary(&p.join("nope")), Err(AppError::Other(e)) if e == "not-a-repo"));
    }
}
