//! Reading and resolving conflicted files.
//!
//! The conflict is rebuilt from the index stages (1 = base, 2 = ours,
//! 3 = theirs) with `git merge-file --diff3`, so the base text is always
//! available and the user's working file is never touched until they save.

use crate::error::AppError;
use crate::git::operation::{git, git_dir};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictKind {
    /// Both sides changed the text: resolvable block by block.
    Text,
    /// At least one side is binary: pick a whole side.
    Binary,
    /// We deleted the file, they modified it.
    DeletedByUs,
    /// They deleted the file, we modified it.
    DeletedByThem,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ConflictSegment {
    Common {
        lines: Vec<String>,
    },
    Conflict {
        ours: Vec<String>,
        base: Vec<String>,
        theirs: Vec<String>,
    },
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ConflictFile {
    pub path: String,
    pub kind: ConflictKind,
    pub segments: Vec<ConflictSegment>,
    /// Whether the merged text ends with a newline (to rebuild it exactly).
    pub ends_with_newline: bool,
}

#[derive(Default)]
struct Stages {
    base: Option<String>,
    ours: Option<String>,
    theirs: Option<String>,
}

fn stages(repo_path: &Path, path: &str) -> Result<Stages, AppError> {
    let out = git(repo_path, &["ls-files", "-u", "-z", "--", path])?;
    let mut st = Stages::default();
    for entry in String::from_utf8_lossy(&out.stdout).split('\0') {
        // "<mode> <sha> <stage>\t<path>"
        let Some((meta, _)) = entry.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split_whitespace();
        let (_mode, sha, stage) = (parts.next(), parts.next(), parts.next());
        let sha = sha.map(str::to_string);
        match stage {
            Some("1") => st.base = sha,
            Some("2") => st.ours = sha,
            Some("3") => st.theirs = sha,
            _ => {}
        }
    }
    if st.base.is_none() && st.ours.is_none() && st.theirs.is_none() {
        return Err(AppError::Other(format!("'{path}' is not in conflict")));
    }
    Ok(st)
}

fn blob(repo_path: &Path, sha: &str) -> Result<Vec<u8>, AppError> {
    let out = git(repo_path, &["cat-file", "blob", sha])?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(out.stdout)
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|b| *b == 0)
}

pub fn get_conflict(repo_path: &Path, path: &str) -> Result<ConflictFile, AppError> {
    let st = stages(repo_path, path)?;
    let empty = |kind| ConflictFile {
        path: path.to_string(),
        kind,
        segments: vec![],
        ends_with_newline: true,
    };

    let (ours_sha, theirs_sha) = match (&st.ours, &st.theirs) {
        (None, _) => return Ok(empty(ConflictKind::DeletedByUs)),
        (_, None) => return Ok(empty(ConflictKind::DeletedByThem)),
        (Some(o), Some(t)) => (o.clone(), t.clone()),
    };

    let ours = blob(repo_path, &ours_sha)?;
    let theirs = blob(repo_path, &theirs_sha)?;
    // add/add conflicts have no common ancestor: merge against empty.
    let base = match &st.base {
        Some(sha) => blob(repo_path, sha)?,
        None => Vec::new(),
    };
    if is_binary(&ours) || is_binary(&theirs) || is_binary(&base) {
        return Ok(empty(ConflictKind::Binary));
    }

    let merged = merge_file(repo_path, &ours, &base, &theirs)?;
    let ends_with_newline = merged.is_empty() || merged.ends_with('\n');
    Ok(ConflictFile {
        path: path.to_string(),
        kind: ConflictKind::Text,
        segments: parse_markers(&merged),
        ends_with_newline,
    })
}

/// 3-way merge in a scratch folder, returning text with diff3 markers.
fn merge_file(
    repo_path: &Path,
    ours: &[u8],
    base: &[u8],
    theirs: &[u8],
) -> Result<String, AppError> {
    // One folder per call: the editor and the assistant may read the same
    // conflict at once.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = git_dir(repo_path)?.join(format!(
        "gitferrum-merge-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir)?;
    let result = (|| {
        let (o, b, t) = (dir.join("ours"), dir.join("base"), dir.join("theirs"));
        std::fs::write(&o, ours)?;
        std::fs::write(&b, base)?;
        std::fs::write(&t, theirs)?;
        let out = std::process::Command::new("git")
            .current_dir(repo_path)
            .args([
                "merge-file",
                "-p",
                "--diff3",
                "-L",
                "ours",
                "-L",
                "base",
                "-L",
                "theirs",
            ])
            .args([&o, &b, &t])
            .output()?;
        // Exit code = number of conflicts; negative (>127 on unix) = error.
        if out.status.code().is_none_or(|c| !(0..=127).contains(&c)) {
            return Err(AppError::Git(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn is_marker(line: &str, marker: &str) -> bool {
    // Markers are 7 chars, optionally followed by a space and a label.
    let line = line.strip_suffix('\r').unwrap_or(line);
    line == marker
        || line
            .strip_prefix(marker)
            .is_some_and(|rest| rest.starts_with(' '))
}

/// Split diff3-style merged text into common and conflicting segments.
/// Lines keep any '\r' so CRLF files round-trip unchanged.
fn parse_markers(text: &str) -> Vec<ConflictSegment> {
    #[derive(PartialEq)]
    enum State {
        Common,
        Ours,
        Base,
        Theirs,
    }

    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut segments = Vec::new();
    let mut common: Vec<String> = Vec::new();
    let (mut ours, mut base, mut theirs) = (Vec::new(), Vec::new(), Vec::new());
    let mut state = State::Common;

    if body.is_empty() && !text.ends_with('\n') {
        return segments;
    }

    for line in body.split('\n') {
        match state {
            State::Common if is_marker(line, "<<<<<<<") => {
                if !common.is_empty() {
                    segments.push(ConflictSegment::Common {
                        lines: std::mem::take(&mut common),
                    });
                }
                state = State::Ours;
            }
            State::Ours if is_marker(line, "|||||||") => state = State::Base,
            State::Ours | State::Base if is_marker(line, "=======") => state = State::Theirs,
            State::Theirs if is_marker(line, ">>>>>>>") => {
                segments.push(ConflictSegment::Conflict {
                    ours: std::mem::take(&mut ours),
                    base: std::mem::take(&mut base),
                    theirs: std::mem::take(&mut theirs),
                });
                state = State::Common;
            }
            State::Common => common.push(line.to_string()),
            State::Ours => ours.push(line.to_string()),
            State::Base => base.push(line.to_string()),
            State::Theirs => theirs.push(line.to_string()),
        }
    }
    if !common.is_empty() {
        segments.push(ConflictSegment::Common { lines: common });
    }
    segments
}

/// Write the resolved content and mark the file as resolved.
pub fn save_resolution(repo_path: &Path, path: &str, content: &str) -> Result<(), AppError> {
    let target = repo_path.join(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, content)?;
    mark_resolved(repo_path, path)
}

/// Stage the file as it is in the working copy (also handles deletions).
pub fn mark_resolved(repo_path: &Path, path: &str) -> Result<(), AppError> {
    let out = git(repo_path, &["add", "-A", "--", path])?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Ours,
    Theirs,
}

/// Resolve by taking one side entirely. If that side deleted the file, the
/// resolution is the deletion.
pub fn resolve_with(repo_path: &Path, path: &str, side: Side) -> Result<(), AppError> {
    let st = stages(repo_path, path)?;
    let (exists, flag) = match side {
        Side::Ours => (st.ours.is_some(), "--ours"),
        Side::Theirs => (st.theirs.is_some(), "--theirs"),
    };
    let out = if exists {
        git(repo_path, &["checkout", flag, "--", path])?
    } else {
        git(repo_path, &["rm", "-q", "--", path])?
    };
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    if exists {
        mark_resolved(repo_path, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::conflict_files;
    use crate::git::operation::tests::{commit_file, new_repo, run};
    use std::fs;

    /// Merge `feature` into `main` where both changed line 2 of f.txt.
    fn conflicted(ours: &str, theirs: &str) -> tempfile::TempDir {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "f.txt", "a\nb\nc\n", "base");
        run(r, &["checkout", "-q", "-b", "feature"]);
        commit_file(r, "f.txt", theirs, "theirs");
        run(r, &["checkout", "-q", "main"]);
        commit_file(r, "f.txt", ours, "ours");
        let _ = git(r, &["merge", "feature"]);
        tmp
    }

    #[test]
    fn reads_segments_with_base() {
        let tmp = conflicted("a\nOURS\nc\n", "a\nTHEIRS\nc\n");
        let c = get_conflict(tmp.path(), "f.txt").unwrap();
        assert_eq!(c.kind, ConflictKind::Text);
        assert!(c.ends_with_newline);
        match &c.segments[..] {
            [ConflictSegment::Common { lines: pre }, ConflictSegment::Conflict { ours, base, theirs }, ConflictSegment::Common { lines: post }] =>
            {
                assert_eq!(pre, &["a"]);
                assert_eq!(ours, &["OURS"]);
                assert_eq!(base, &["b"]);
                assert_eq!(theirs, &["THEIRS"]);
                assert_eq!(post, &["c"]);
            }
            other => panic!("unexpected segments: {other:?}"),
        }
    }

    #[test]
    fn reading_does_not_touch_the_working_file() {
        let tmp = conflicted("a\nOURS\nc\n", "a\nTHEIRS\nc\n");
        let before = fs::read_to_string(tmp.path().join("f.txt")).unwrap();
        get_conflict(tmp.path(), "f.txt").unwrap();
        assert_eq!(
            fs::read_to_string(tmp.path().join("f.txt")).unwrap(),
            before
        );
    }

    #[test]
    fn save_resolution_marks_resolved() {
        let tmp = conflicted("a\nOURS\nc\n", "a\nTHEIRS\nc\n");
        let r = tmp.path();
        save_resolution(r, "f.txt", "a\nOURS\nTHEIRS\nc\n").unwrap();
        assert!(conflict_files(r).is_empty());
        assert_eq!(run(r, &["show", ":f.txt"]), "a\nOURS\nTHEIRS\nc");
    }

    #[test]
    fn resolve_with_theirs() {
        let tmp = conflicted("a\nOURS\nc\n", "a\nTHEIRS\nc\n");
        let r = tmp.path();
        resolve_with(r, "f.txt", Side::Theirs).unwrap();
        assert!(conflict_files(r).is_empty());
        assert_eq!(
            fs::read_to_string(r.join("f.txt")).unwrap(),
            "a\nTHEIRS\nc\n"
        );
    }

    #[test]
    fn reads_the_same_conflict_from_several_threads() {
        let dir = conflicted("ours\n", "theirs\n");
        let p = dir.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let p = p.clone();
                std::thread::spawn(move || get_conflict(&p, "f.txt").map(|f| f.segments.len()))
            })
            .collect();
        for h in handles {
            assert!(h.join().unwrap().is_ok());
        }
    }

    #[test]
    fn modify_delete_conflict() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "f.txt", "a\n", "base");
        run(r, &["checkout", "-q", "-b", "feature"]);
        run(r, &["rm", "-q", "f.txt"]);
        run(r, &["commit", "-q", "-m", "delete"]);
        run(r, &["checkout", "-q", "main"]);
        commit_file(r, "f.txt", "changed\n", "modify");
        let _ = git(r, &["merge", "feature"]);

        let c = get_conflict(r, "f.txt").unwrap();
        assert_eq!(c.kind, ConflictKind::DeletedByThem);

        resolve_with(r, "f.txt", Side::Theirs).unwrap();
        assert!(conflict_files(r).is_empty());
        assert!(!r.join("f.txt").exists());
    }

    #[test]
    fn parse_crlf_and_no_trailing_newline() {
        let segs = parse_markers(
            "x\r\n<<<<<<< ours\r\n1\r\n||||||| base\r\n0\r\n=======\r\n2\r\n>>>>>>> theirs\r\ny",
        );
        assert_eq!(segs.len(), 3);
        if let ConflictSegment::Conflict { ours, theirs, .. } = &segs[1] {
            assert_eq!(ours, &["1\r"]);
            assert_eq!(theirs, &["2\r"]);
        } else {
            panic!("expected a conflict");
        }
        if let ConflictSegment::Common { lines } = &segs[2] {
            assert_eq!(lines, &["y"]);
        }
    }

    #[test]
    fn not_in_conflict_is_an_error() {
        let tmp = new_repo();
        commit_file(tmp.path(), "f.txt", "a\n", "base");
        assert!(get_conflict(tmp.path(), "f.txt").is_err());
    }
}
