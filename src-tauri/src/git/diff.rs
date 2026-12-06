use crate::error::AppError;
use crate::types::{DiffHunk, DiffLine, DiffResult, DiffStats, FileDiff, FileStatus, LineKind};
use serde::Serialize;
use std::path::Path;
use std::process::Command;

/// Run a git diff-like command and parse its unified output.
fn run_diff(repo_path: &Path, args: &[&str]) -> Result<DiffResult, AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        // Keep UTF-8 paths readable instead of octal-escaped.
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .output()?;

    // `diff --no-index` exits with 1 when files differ; only >1 is an error.
    if output.status.code().is_none_or(|c| c > 1) {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    parse_unified_diff(&String::from_utf8_lossy(&output.stdout))
}

const DIFF_FLAGS: [&str; 4] = ["--unified=3", "--no-color", "--no-ext-diff", "-M"];

/// `-w`: compare lines ignoring all whitespace (indentation, trailing
/// spaces, CRLF). Such a diff cannot be turned back into a patch, so hunk
/// staging is off while it is shown.
fn whitespace_flag(args: &mut Vec<&str>, ignore_whitespace: bool) {
    if ignore_whitespace {
        args.push("-w");
    }
}

/// Get diff between two commits, a commit and its first parent, or the
/// working directory and a commit.
pub fn get_diff(
    repo_path: &Path,
    from_hash: Option<&str>,
    to_hash: Option<&str>,
    ignore_whitespace: bool,
) -> Result<DiffResult, AppError> {
    let mut args: Vec<&str> = Vec::new();
    match (from_hash, to_hash) {
        (Some(from), Some(to)) => args.extend(["diff", from, to]),
        // What the commit introduced. `show` also handles root commits, and
        // merges are compared with their first parent like most git UIs do.
        (Some(hash), None) => {
            args.extend(["show", "--format=", "--diff-merges=first-parent", hash])
        }
        (None, Some(hash)) => args.extend(["diff", hash]),
        (None, None) => args.push("diff"),
    }
    args.extend(DIFF_FLAGS);
    whitespace_flag(&mut args, ignore_whitespace);
    run_diff(repo_path, &args)
}

/// Commits listed in a comparison (one side's own commits).
const COMPARE_COMMITS: usize = 200;

/// A commit only one side of a comparison has.
#[derive(Debug, Clone, Serialize)]
pub struct CompareCommit {
    pub oid: String,
    pub short_oid: String,
    pub subject: String,
    pub author_name: String,
    pub timestamp: i64,
}

/// Two references compared: what changes from `from` to `to`, and the
/// commits each has that the other does not.
#[derive(Debug, Clone, Serialize)]
pub struct CompareResult {
    /// The commits the diff compares (with `since_base`, `from` is the
    /// merge base).
    pub from: String,
    pub to: String,
    /// Where the two diverged, if they share history.
    pub base: Option<String>,
    /// Commits in `to` but not in `from`, newest first (at most 200).
    pub ahead: Vec<CompareCommit>,
    pub ahead_count: usize,
    /// Commits in `from` but not in `to`.
    pub behind_count: usize,
    pub diff: DiffResult,
}

fn git_text(repo: &Path, args: &[&str]) -> Result<String, AppError> {
    let out = Command::new("git").current_dir(repo).args(args).output()?;
    if !out.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The commit a branch, tag or hash names.
fn resolve_commit(repo: &Path, rev: &str) -> Result<String, AppError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(AppError::Other(format!("Invalid revision '{rev}'")));
    }
    git_text(
        repo,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )
    .map(|s| s.trim().to_string())
    .map_err(|_| AppError::Other(format!("Unknown revision '{rev}'")))
}

fn count(repo: &Path, range: &str) -> Result<usize, AppError> {
    Ok(git_text(repo, &["rev-list", "--count", range])?
        .trim()
        .parse()
        .unwrap_or(0))
}

/// Compare two branches, tags or commits. With `since_base`, the diff only
/// shows what `to` changed since the two diverged (like `from...to`), not
/// what `from` changed meanwhile.
pub fn compare(
    repo: &Path,
    from: &str,
    to: &str,
    since_base: bool,
    ignore_whitespace: bool,
) -> Result<CompareResult, AppError> {
    let from = resolve_commit(repo, from)?;
    let to = resolve_commit(repo, to)?;
    let base = git_text(repo, &["merge-base", &from, &to])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let diff_from = match (&base, since_base) {
        (Some(b), true) => b.clone(),
        _ => from.clone(),
    };

    let mut args = vec!["diff"];
    args.extend(DIFF_FLAGS);
    whitespace_flag(&mut args, ignore_whitespace);
    args.extend([diff_from.as_str(), to.as_str(), "--"]);
    let diff = run_diff(repo, &args)?;

    let ahead_range = format!("{from}..{to}");
    let limit = format!("-n{COMPARE_COMMITS}");
    let ahead = git_text(
        repo,
        &[
            "log",
            &limit,
            "--format=%H%x00%h%x00%an%x00%at%x00%s",
            &ahead_range,
            "--",
        ],
    )?
    .lines()
    .filter_map(|l| {
        let mut p = l.splitn(5, '\0');
        Some(CompareCommit {
            oid: p.next()?.to_string(),
            short_oid: p.next()?.to_string(),
            author_name: p.next()?.to_string(),
            timestamp: p.next()?.parse().unwrap_or(0),
            subject: p.next().unwrap_or("").to_string(),
        })
    })
    .collect();

    Ok(CompareResult {
        ahead,
        ahead_count: count(repo, &ahead_range)?,
        behind_count: count(repo, &format!("{to}..{from}"))?,
        from: diff_from,
        to,
        base,
        diff,
    })
}

/// What one commit did to one file. `old_path` (a rename's source) is
/// passed too so git pairs both sides instead of showing an add.
pub fn get_commit_file_diff(
    repo_path: &Path,
    commit: &str,
    path: &str,
    old_path: Option<&str>,
    ignore_whitespace: bool,
) -> Result<DiffResult, AppError> {
    let mut args = vec!["show", "--format=", "--diff-merges=first-parent"];
    args.extend(DIFF_FLAGS);
    whitespace_flag(&mut args, ignore_whitespace);
    args.extend([commit, "--"]);
    if let Some(old) = old_path {
        args.push(old);
    }
    args.push(path);
    run_diff(repo_path, &args)
}

/// Get diff of staged changes
pub fn get_staged_diff(repo_path: &Path) -> Result<DiffResult, AppError> {
    let mut args = vec!["diff", "--cached"];
    args.extend(DIFF_FLAGS);
    run_diff(repo_path, &args)
}

/// Which side of the working copy a file's changes live on.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Staged,
    Unstaged,
    Untracked,
}

/// Diff of a single working-copy file. `old_path` is the source of a rename,
/// so both sides are compared instead of showing an add plus a delete.
pub fn get_file_diff(
    repo_path: &Path,
    path: &str,
    old_path: Option<&str>,
    kind: ChangeKind,
) -> Result<DiffResult, AppError> {
    get_file_diff_with(repo_path, path, old_path, kind, false)
}

pub fn get_file_diff_with(
    repo_path: &Path,
    path: &str,
    old_path: Option<&str>,
    kind: ChangeKind,
    ignore_whitespace: bool,
) -> Result<DiffResult, AppError> {
    let mut args: Vec<&str> = Vec::new();
    match kind {
        ChangeKind::Staged => args.extend(["diff", "--cached"]),
        ChangeKind::Unstaged => args.push("diff"),
        ChangeKind::Untracked => args.extend(["diff", "--no-index"]),
    }
    args.extend(DIFF_FLAGS);
    whitespace_flag(&mut args, ignore_whitespace);
    args.push("--");
    match kind {
        ChangeKind::Untracked => args.extend(["/dev/null", path]),
        _ => {
            if let Some(old) = old_path {
                args.push(old);
            }
            args.push(path);
        }
    }
    run_diff(repo_path, &args)
}

fn parse_unified_diff(diff_text: &str) -> Result<DiffResult, AppError> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut current: Option<FileDiff> = None;
    let mut hunk: Option<DiffHunk> = None;
    let mut old_line: u32 = 0;
    let mut new_line: u32 = 0;
    let mut total_insertions: usize = 0;
    let mut total_deletions: usize = 0;

    fn finish(
        files: &mut Vec<FileDiff>,
        current: &mut Option<FileDiff>,
        hunk: &mut Option<DiffHunk>,
    ) {
        if let Some(mut file) = current.take() {
            if let Some(h) = hunk.take() {
                file.hunks.push(h);
            }
            files.push(file);
        }
    }

    // Split on '\n' only: `lines()` would also eat the '\r' of CRLF files,
    // and patches built from this diff must reproduce lines byte for byte.
    let body = diff_text.strip_suffix('\n').unwrap_or(diff_text);
    for line in body.split('\n') {
        if body.is_empty() {
            break;
        }
        // Hunk lines always start with ' ', '+', '-' or '\', so these two
        // headers can never be confused with file content.
        if line.starts_with("diff --git ") || line.starts_with("diff --cc ") {
            finish(&mut files, &mut current, &mut hunk);
            current = Some(FileDiff {
                path: extract_path_from_diff_header(line),
                old_path: None,
                status: FileStatus::Modified,
                hunks: Vec::new(),
                is_binary: false,
            });
            continue;
        }

        let Some(file) = current.as_mut() else {
            continue;
        };

        if line.starts_with("@@") {
            if let Some(h) = hunk.take() {
                file.hunks.push(h);
            }
            let (old_start, new_start) = parse_hunk_header(line);
            old_line = old_start;
            new_line = new_start;
            hunk = Some(DiffHunk {
                header: line.to_string(),
                lines: Vec::new(),
            });
            continue;
        }

        match hunk.as_mut() {
            // File header (between "diff --git" and the first "@@").
            None => {
                if line.starts_with("new file") {
                    file.status = FileStatus::Added;
                } else if line.starts_with("deleted file") {
                    file.status = FileStatus::Deleted;
                } else if let Some(p) = line.strip_prefix("rename from ") {
                    file.status = FileStatus::Renamed;
                    file.old_path = Some(unquote_path(p));
                } else if let Some(p) = line.strip_prefix("rename to ") {
                    file.path = unquote_path(p);
                } else if let Some(p) = line.strip_prefix("copy from ") {
                    file.status = FileStatus::Copied;
                    file.old_path = Some(unquote_path(p));
                } else if let Some(p) = line.strip_prefix("copy to ") {
                    file.path = unquote_path(p);
                } else if line.starts_with("Binary files") || line.starts_with("GIT binary patch") {
                    file.is_binary = true;
                } else if let Some(p) = line.strip_prefix("+++ ") {
                    // git appends a tab to names containing spaces.
                    let p = p.strip_suffix('\t').unwrap_or(p);
                    if p != "/dev/null" {
                        file.path = strip_side_prefix(&unquote_path(p));
                    }
                }
            }
            Some(h) => {
                if let Some(content) = line.strip_prefix('+') {
                    total_insertions += 1;
                    h.lines.push(DiffLine {
                        kind: LineKind::Add,
                        content: content.to_string(),
                        old_line_no: None,
                        new_line_no: Some(new_line),
                        no_eol: false,
                    });
                    new_line += 1;
                } else if let Some(content) = line.strip_prefix('-') {
                    total_deletions += 1;
                    h.lines.push(DiffLine {
                        kind: LineKind::Remove,
                        content: content.to_string(),
                        old_line_no: Some(old_line),
                        new_line_no: None,
                        no_eol: false,
                    });
                    old_line += 1;
                } else if line.starts_with('\\') {
                    // "\ No newline at end of file" qualifies the previous line.
                    if let Some(last) = h.lines.last_mut() {
                        last.no_eol = true;
                    }
                } else {
                    let content = line.strip_prefix(' ').unwrap_or(line);
                    h.lines.push(DiffLine {
                        kind: LineKind::Context,
                        content: content.to_string(),
                        old_line_no: Some(old_line),
                        new_line_no: Some(new_line),
                        no_eol: false,
                    });
                    old_line += 1;
                    new_line += 1;
                }
            }
        }
    }
    finish(&mut files, &mut current, &mut hunk);

    let files_changed = files.len();
    Ok(DiffResult {
        files,
        stats: DiffStats {
            files_changed,
            insertions: total_insertions,
            deletions: total_deletions,
        },
    })
}

/// Undo git's C-style quoting of unusual paths ("a/tab\there").
fn unquote_path(p: &str) -> String {
    let Some(inner) = p.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return p.to_string();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'"') => bytes.push(b'"'),
            Some(b'\\') => bytes.push(b'\\'),
            Some(d @ b'0'..=b'7') => {
                // Octal byte (\303\261 → ñ)
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    if let Some(&n @ b'0'..=b'7') = chars.peek() {
                        v = v * 8 + (n - b'0') as u32;
                        chars.next();
                    }
                }
                bytes.push(v as u8);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).to_string()
}

fn strip_side_prefix(p: &str) -> String {
    p.strip_prefix("a/")
        .or_else(|| p.strip_prefix("b/"))
        .unwrap_or(p)
        .to_string()
}

fn extract_path_from_diff_header(line: &str) -> String {
    // "diff --git a/path/to/file b/path/to/file" — refined later by the
    // "+++" / "rename to" lines, which are unambiguous.
    if let Some(b_part) = line.split(" b/").last() {
        b_part.to_string()
    } else {
        line.to_string()
    }
}

fn parse_hunk_header(line: &str) -> (u32, u32) {
    // @@ -old_start,old_count +new_start,new_count @@ optional context
    let parts: Vec<&str> = line.split_whitespace().collect();
    let old_start = parts
        .get(1)
        .and_then(|s| s.strip_prefix('-'))
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let new_start = parts
        .get(2)
        .and_then(|s| s.strip_prefix('+'))
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    (old_start, new_start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_path() -> PathBuf {
        crate::test_support::fixture_repo().to_path_buf()
    }

    #[test]
    fn test_parse_hunk_header() {
        let (old, new) = parse_hunk_header("@@ -10,5 +20,8 @@ fn example()");
        assert_eq!(old, 10);
        assert_eq!(new, 20);
    }

    #[test]
    fn test_parse_hunk_header_no_count() {
        let (old, new) = parse_hunk_header("@@ -1 +1 @@");
        assert_eq!(old, 1);
        assert_eq!(new, 1);
    }

    #[test]
    fn test_extract_path_from_diff_header() {
        let path = extract_path_from_diff_header("diff --git a/src/main.rs b/src/main.rs");
        assert_eq!(path, "src/main.rs");
    }

    #[test]
    fn test_parse_unified_diff() {
        let diff_text = r#"diff --git a/file.txt b/file.txt
new file mode 100644
--- /dev/null
+++ b/file.txt
@@ -0,0 +1,3 @@
+line 1
+line 2
+line 3
"#;
        let result = parse_unified_diff(diff_text).unwrap();
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].path, "file.txt");
        assert!(matches!(result.files[0].status, FileStatus::Added));
        assert_eq!(result.stats.insertions, 3);
        assert_eq!(result.stats.deletions, 0);
    }

    #[test]
    fn test_parse_unified_diff_modification() {
        let diff_text = r#"diff --git a/file.txt b/file.txt
--- a/file.txt
+++ b/file.txt
@@ -1,3 +1,3 @@
 line 1
-old line 2
+new line 2
 line 3
"#;
        let result = parse_unified_diff(diff_text).unwrap();
        assert_eq!(result.files.len(), 1);
        assert!(matches!(result.files[0].status, FileStatus::Modified));
        assert_eq!(result.stats.insertions, 1);
        assert_eq!(result.stats.deletions, 1);
        assert_eq!(result.files[0].hunks.len(), 1);
        assert_eq!(result.files[0].hunks[0].lines.len(), 4); // 1 context + 1 remove + 1 add + 1 context
    }

    #[test]
    fn test_get_diff_on_fixture() {
        let path = fixture_path();
        // Diff working directory vs HEAD (should have unstaged changes)
        let result = get_diff(&path, None, None, false).unwrap();
        // We have unstaged modifications to file1.txt
        assert!(
            result.files.iter().any(|f| f.path == "file1.txt"),
            "Should find modified file1.txt"
        );
    }

    #[test]
    fn test_get_diff_between_commits() {
        let path = fixture_path();
        // Get two commit hashes from git log
        let output = std::process::Command::new("git")
            .current_dir(&path)
            .args(["log", "--oneline", "-2", "--format=%H"])
            .output()
            .unwrap();
        let hashes: Vec<&str> = std::str::from_utf8(&output.stdout)
            .unwrap()
            .trim()
            .lines()
            .collect();

        if hashes.len() == 2 {
            let result = get_diff(&path, Some(hashes[1]), Some(hashes[0]), false).unwrap();
            assert!(
                !result.files.is_empty(),
                "Diff between commits should have files"
            );
        }
    }

    #[test]
    fn test_no_newline_marker_does_not_shift_lines() {
        let diff_text = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n";
        let r = parse_unified_diff(diff_text).unwrap();
        let lines = &r.files[0].hunks[0].lines;
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2].new_line_no, Some(2));
    }

    #[test]
    fn test_rename_with_spaces_in_path() {
        let diff_text = "diff --git a/old b/x b/new b/y\nsimilarity index 90%\nrename from old b/x\nrename to new b/y\n";
        let r = parse_unified_diff(diff_text).unwrap();
        assert_eq!(r.files[0].path, "new b/y");
        assert_eq!(r.files[0].old_path.as_deref(), Some("old b/x"));
        assert!(matches!(r.files[0].status, FileStatus::Renamed));
    }

    #[test]
    fn test_removed_line_that_looks_like_a_header() {
        let diff_text =
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,1 @@\n--- a/x\n-new file\n+keep\n";
        let r = parse_unified_diff(diff_text).unwrap();
        assert_eq!(r.files[0].path, "f");
        assert!(matches!(r.files[0].status, FileStatus::Modified));
        assert_eq!(r.stats.deletions, 2);
    }

    #[test]
    fn test_unquote_octal_utf8() {
        assert_eq!(unquote_path("\"b/a\\303\\261o.txt\""), "b/año.txt");
        assert_eq!(unquote_path("plain.txt"), "plain.txt");
    }

    #[test]
    fn test_root_commit_has_a_diff() {
        let path = fixture_path();
        let out = std::process::Command::new("git")
            .current_dir(&path)
            .args(["rev-list", "--max-parents=0", "HEAD"])
            .output()
            .unwrap();
        let root = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let result = get_diff(&path, Some(&root), None, false).unwrap();
        assert!(result.files.iter().any(|f| f.path == "README.md"));
    }

    #[test]
    fn test_ignore_whitespace() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let git = |args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(p)
                .args(args)
                .output()
                .unwrap()
                .status
                .success());
        };
        git(&["init", "-q"]);
        std::fs::write(p.join("a.txt"), "fn x() {\nbody\n}\nkeep\n").unwrap();
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "1",
        ]);
        // Re-indent one line and really change another.
        std::fs::write(p.join("a.txt"), "fn x() {\n    body\n}\nchanged\n").unwrap();

        let all = get_file_diff_with(p, "a.txt", None, ChangeKind::Unstaged, false).unwrap();
        assert_eq!(all.stats.insertions, 2);
        let ws = get_file_diff_with(p, "a.txt", None, ChangeKind::Unstaged, true).unwrap();
        assert_eq!(ws.stats.insertions, 1);
        assert_eq!(ws.stats.deletions, 1);

        // Only whitespace changed: no hunks left.
        std::fs::write(p.join("a.txt"), "fn x() {\n    body\n}\nkeep\n").unwrap();
        let only_ws = get_diff(p, None, None, true).unwrap();
        assert_eq!(only_ws.stats.insertions + only_ws.stats.deletions, 0);
    }

    #[test]
    fn test_file_diff_by_kind() {
        let path = fixture_path();
        let unstaged = get_file_diff(&path, "file1.txt", None, ChangeKind::Unstaged).unwrap();
        assert_eq!(unstaged.files.len(), 1);
        assert_eq!(unstaged.stats.insertions, 1);

        let untracked = get_file_diff(&path, "unstaged.txt", None, ChangeKind::Untracked).unwrap();
        assert_eq!(untracked.files.len(), 1);
        assert_eq!(untracked.files[0].path, "unstaged.txt");
        assert!(matches!(untracked.files[0].status, FileStatus::Added));

        let staged = get_file_diff(&path, "file1.txt", None, ChangeKind::Staged).unwrap();
        assert!(staged.files.is_empty());
    }

    #[test]
    fn compares_two_branches_directly_and_since_they_diverged() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "shared.txt", "one\n", "base");
        run(r, &["checkout", "-q", "-b", "feature"]);
        commit_file(r, "feature.txt", "f\n", "feat: add feature");
        commit_file(r, "shared.txt", "one\ntwo\n", "feat: extend shared");
        run(r, &["checkout", "-q", "main"]);
        commit_file(r, "main.txt", "m\n", "main only");

        let c = compare(r, "main", "feature", true, false).unwrap();
        let base = run(r, &["merge-base", "main", "feature"]);
        assert_eq!(c.base.as_deref(), Some(base.trim()));
        assert_eq!(c.from, base.trim());
        assert_eq!(c.ahead_count, 2);
        assert_eq!(c.behind_count, 1);
        let subjects: Vec<_> = c.ahead.iter().map(|a| a.subject.as_str()).collect();
        assert_eq!(subjects, ["feat: extend shared", "feat: add feature"]);
        let mut paths: Vec<_> = c.diff.files.iter().map(|f| f.path.as_str()).collect();
        paths.sort();
        // Since they diverged: main's own file is not part of it.
        assert_eq!(paths, ["feature.txt", "shared.txt"]);

        // Directly: main.txt shows up as deleted on the way to feature.
        let d = compare(r, "main", "feature", false, false).unwrap();
        assert!(d
            .diff
            .files
            .iter()
            .any(|f| f.path == "main.txt" && matches!(f.status, FileStatus::Deleted)));

        // Swapped: what main has that feature does not.
        let s = compare(r, "feature", "main", true, false).unwrap();
        assert_eq!((s.ahead_count, s.behind_count), (1, 2));

        assert!(compare(r, "main", "nope", true, false).is_err());
        assert!(compare(r, "--output=x", "main", true, false).is_err());
    }
}
