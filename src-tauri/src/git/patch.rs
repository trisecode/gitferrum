//! Stage, unstage or discard parts of a file: whole hunks or single lines.
//!
//! The diff is recomputed here (never trusted from the UI), the requested hunk
//! is found by its header, and a patch holding only the selected lines is fed
//! to `git apply`.

use crate::error::AppError;
use crate::git::diff::{get_file_diff, ChangeKind};
use crate::types::{DiffHunk, FileStatus, LineKind};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PatchAction {
    /// Worktree → index (from the unstaged diff).
    Stage,
    /// Index → back to HEAD (from the staged diff).
    Unstage,
    /// Throw away worktree changes (from the unstaged diff).
    Discard,
}

impl PatchAction {
    fn source(self) -> ChangeKind {
        match self {
            PatchAction::Stage | PatchAction::Discard => ChangeKind::Unstaged,
            PatchAction::Unstage => ChangeKind::Staged,
        }
    }

    /// Reverse patches are applied "backwards", which flips how unselected
    /// lines must be treated when building them.
    fn reverse(self) -> bool {
        !matches!(self, PatchAction::Stage)
    }

    fn apply_args(self) -> &'static [&'static str] {
        match self {
            PatchAction::Stage => &["--cached"],
            PatchAction::Unstage => &["--cached", "--reverse"],
            PatchAction::Discard => &["--reverse"],
        }
    }
}

/// Apply `action` to one hunk of `path`. With `lines`, only those line
/// indices (into the hunk's lines) are included; otherwise the whole hunk.
pub fn apply_selection(
    repo_path: &Path,
    path: &str,
    hunk_header: &str,
    lines: Option<&[usize]>,
    action: PatchAction,
) -> Result<(), AppError> {
    let diff = get_file_diff(repo_path, path, None, action.source())?;
    let file = diff
        .files
        .into_iter()
        .find(|f| f.path == path)
        .ok_or_else(|| {
            AppError::Other("The file has no such changes anymore. Refresh and try again.".into())
        })?;

    if !matches!(file.status, FileStatus::Modified) || file.is_binary {
        return Err(AppError::Other(
            "Partial changes are only supported for modified text files; use the whole file instead.".into(),
        ));
    }

    let hunk = file
        .hunks
        .iter()
        .find(|h| h.header == hunk_header)
        .ok_or_else(|| {
            AppError::Other("The diff changed since it was shown. Refresh and try again.".into())
        })?;

    let patch = build_patch(path, hunk, lines, action.reverse())?;
    run_git_apply(repo_path, action.apply_args(), &patch)
}

/// Build a single-hunk patch keeping only the selected `+`/`-` lines.
///
/// Forward (stage): an unselected `+` is dropped (not added) and an
/// unselected `-` becomes context (the line stays).
/// Reverse (unstage/discard): the patch is applied backwards, so an
/// unselected `+` becomes context and an unselected `-` is dropped.
fn build_patch(
    path: &str,
    hunk: &DiffHunk,
    selected: Option<&[usize]>,
    reverse: bool,
) -> Result<String, AppError> {
    let is_selected = |i: usize| selected.is_none_or(|s| s.contains(&i));

    let mut body = String::new();
    let (mut old_count, mut new_count, mut changes) = (0u32, 0u32, 0u32);

    for (i, line) in hunk.lines.iter().enumerate() {
        let prefix = match (&line.kind, is_selected(i), reverse) {
            (LineKind::Context, _, _) => ' ',
            (LineKind::Add, true, _) | (LineKind::Remove, true, _) => {
                changes += 1;
                if matches!(line.kind, LineKind::Add) {
                    '+'
                } else {
                    '-'
                }
            }
            (LineKind::Add, false, false) | (LineKind::Remove, false, true) => continue,
            (LineKind::Add, false, true) | (LineKind::Remove, false, false) => ' ',
        };
        match prefix {
            ' ' => {
                old_count += 1;
                new_count += 1;
            }
            '-' => old_count += 1,
            _ => new_count += 1,
        }
        body.push(prefix);
        body.push_str(&line.content);
        body.push('\n');
        if line.no_eol {
            body.push_str("\\ No newline at end of file\n");
        }
    }

    if changes == 0 {
        return Err(AppError::Other("No changed lines selected.".into()));
    }

    let (old_start, new_start) = hunk_starts(&hunk.header);
    let quoted = quote_path(path);
    let (a, b) = (prefixed(&quoted, "a/"), prefixed(&quoted, "b/"));
    Ok(format!(
        "diff --git {a} {b}\n--- {a}\n+++ {b}\n@@ -{old_start},{old_count} +{new_start},{new_count} @@\n{body}"
    ))
}

/// `a/` + path, keeping git's quotes around the whole name when needed.
fn prefixed(quoted: &str, side: &str) -> String {
    match quoted.strip_prefix('"').and_then(|q| q.strip_suffix('"')) {
        Some(inner) => format!("\"{side}{inner}\""),
        None => format!("{side}{quoted}"),
    }
}

/// C-style quote a path the way git does when it contains special characters.
fn quote_path(path: &str) -> String {
    if !path
        .chars()
        .any(|c| c == '"' || c == '\\' || (c as u32) < 0x20)
    {
        return path.to_string();
    }
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\{:03o}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn hunk_starts(header: &str) -> (u32, u32) {
    let mut parts = header.split_whitespace().skip(1);
    let start = |s: Option<&str>, sign: char| {
        s.and_then(|s| s.strip_prefix(sign))
            .and_then(|s| s.split(',').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };
    let old = start(parts.next(), '-');
    let new = start(parts.next(), '+');
    (old, new)
}

fn run_git_apply(repo_path: &Path, args: &[&str], patch: &str) -> Result<(), AppError> {
    let mut child = Command::new("git")
        .current_dir(repo_path)
        .args(["apply", "--recount", "--whitespace=nowarn"])
        .args(args)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    child
        .stdin
        .take()
        .ok_or_else(|| AppError::Other("Failed to open git apply stdin".into()))?
        .write_all(patch.as_bytes())?;

    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(AppError::Git(format!(
            "git apply failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    /// Repo with `name` committed as `content`, then overwritten by `changed`.
    fn repo_with_change(name: &str, content: &str, changed: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        git(r, &["init", "-q"]);
        git(r, &["config", "user.name", "Test User"]);
        git(r, &["config", "user.email", "test@test.com"]);
        git(r, &["config", "core.autocrlf", "false"]);
        fs::write(r.join(name), content).unwrap();
        git(r, &["add", "."]);
        git(r, &["commit", "-q", "-m", "init"]);
        fs::write(r.join(name), changed).unwrap();
        tmp
    }

    fn numbered(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("line {i}")).collect()
    }

    fn hunks(repo: &Path, path: &str, kind: ChangeKind) -> Vec<DiffHunk> {
        get_file_diff(repo, path, None, kind)
            .unwrap()
            .files
            .into_iter()
            .next()
            .map(|f| f.hunks)
            .unwrap_or_default()
    }

    #[test]
    fn stage_one_hunk_of_two() {
        let base = numbered(30);
        let mut changed = base.clone();
        changed[1] = "CHANGED 2".into();
        changed[24] = "CHANGED 25".into();
        let tmp = repo_with_change(
            "f.txt",
            &(base.join("\n") + "\n"),
            &(changed.join("\n") + "\n"),
        );
        let r = tmp.path();

        let unstaged = hunks(r, "f.txt", ChangeKind::Unstaged);
        assert_eq!(unstaged.len(), 2);
        apply_selection(r, "f.txt", &unstaged[0].header, None, PatchAction::Stage).unwrap();

        let staged = git(r, &["diff", "--cached"]);
        assert!(staged.contains("+CHANGED 2"));
        assert!(!staged.contains("CHANGED 25"));
        assert_eq!(hunks(r, "f.txt", ChangeKind::Unstaged).len(), 1);
    }

    #[test]
    fn stage_single_line_of_a_replacement() {
        // line 5 replaced by two new lines; stage only the first new line,
        // without removing the old one.
        let base = numbered(10);
        let mut changed = base.clone();
        changed.splice(4..5, ["NEW A".to_string(), "NEW B".to_string()]);
        let tmp = repo_with_change(
            "f.txt",
            &(base.join("\n") + "\n"),
            &(changed.join("\n") + "\n"),
        );
        let r = tmp.path();

        let hunk = &hunks(r, "f.txt", ChangeKind::Unstaged)[0];
        let idx = hunk
            .lines
            .iter()
            .position(|l| l.content == "NEW A")
            .unwrap();
        apply_selection(r, "f.txt", &hunk.header, Some(&[idx]), PatchAction::Stage).unwrap();

        let index = git(r, &["show", ":f.txt"]);
        assert!(
            index.contains("line 5\nNEW A\nline 6") || index.contains("NEW A\nline 5"),
            "index content:\n{index}"
        );
        assert!(!index.contains("NEW B"));
        assert!(
            index.contains("line 5"),
            "unselected removal must keep the line"
        );
    }

    #[test]
    fn unstage_single_line() {
        let base = numbered(10);
        let mut changed = base.clone();
        changed[2] = "X3".into();
        changed[3] = "X4".into();
        let tmp = repo_with_change(
            "f.txt",
            &(base.join("\n") + "\n"),
            &(changed.join("\n") + "\n"),
        );
        let r = tmp.path();
        git(r, &["add", "f.txt"]);

        let hunk = &hunks(r, "f.txt", ChangeKind::Staged)[0];
        let sel: Vec<usize> = hunk
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.content == "X4" || l.content == "line 4")
            .map(|(i, _)| i)
            .collect();
        apply_selection(r, "f.txt", &hunk.header, Some(&sel), PatchAction::Unstage).unwrap();

        let index = git(r, &["show", ":f.txt"]);
        assert!(index.contains("X3"));
        assert!(index.contains("line 4"));
        assert!(!index.contains("X4"));
        // Worktree untouched
        assert!(fs::read_to_string(r.join("f.txt")).unwrap().contains("X4"));
    }

    #[test]
    fn discard_hunk_restores_worktree() {
        let base = numbered(30);
        let mut changed = base.clone();
        changed[1] = "CHANGED 2".into();
        changed[24] = "CHANGED 25".into();
        let tmp = repo_with_change(
            "f.txt",
            &(base.join("\n") + "\n"),
            &(changed.join("\n") + "\n"),
        );
        let r = tmp.path();

        let h = hunks(r, "f.txt", ChangeKind::Unstaged);
        apply_selection(r, "f.txt", &h[1].header, None, PatchAction::Discard).unwrap();

        let content = fs::read_to_string(r.join("f.txt")).unwrap();
        assert!(content.contains("CHANGED 2"));
        assert!(!content.contains("CHANGED 25"));
        assert!(content.contains("line 25"));
    }

    #[test]
    fn crlf_and_spaces_in_path() {
        let base = "a\r\nb\r\nc\r\n";
        let changed = "a\r\nB\r\nc\r\n";
        let tmp = repo_with_change("dir con espacio.txt", base, changed);
        let r = tmp.path();

        let h = hunks(r, "dir con espacio.txt", ChangeKind::Unstaged);
        apply_selection(
            r,
            "dir con espacio.txt",
            &h[0].header,
            None,
            PatchAction::Stage,
        )
        .unwrap();
        assert_eq!(git(r, &["show", ":dir con espacio.txt"]), changed);
    }

    #[test]
    fn file_without_trailing_newline() {
        let tmp = repo_with_change("f.txt", "a\nb", "a\nB");
        let r = tmp.path();
        let h = hunks(r, "f.txt", ChangeKind::Unstaged);
        apply_selection(r, "f.txt", &h[0].header, None, PatchAction::Stage).unwrap();
        assert_eq!(git(r, &["show", ":f.txt"]), "a\nB");
    }

    #[test]
    fn stale_header_is_rejected() {
        let tmp = repo_with_change("f.txt", "a\n", "b\n");
        let err = apply_selection(
            tmp.path(),
            "f.txt",
            "@@ -9,9 +9,9 @@",
            None,
            PatchAction::Stage,
        );
        assert!(err.is_err());
    }

    #[test]
    fn quoting_special_paths() {
        assert_eq!(quote_path("plain name.txt"), "plain name.txt");
        assert_eq!(quote_path("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_path("tab\there"), "\"tab\\there\"");
    }
}
