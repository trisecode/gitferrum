//! Proposals for conflict blocks: the model sees each block (current,
//! base and incoming) with the lines around it and answers with merged
//! text and a reason. Nothing is written: the editor shows the proposal
//! for the user to accept or edit.

use super::{ai_err, check_size, language_name, Task};
use crate::error::AppError;
use crate::git::conflict::{get_conflict, ConflictFile, ConflictKind, ConflictSegment};
use crate::git::operation::{current_operation, git_ok, RepoOperation};
use std::path::Path;

/// Unchanged lines shown on each side of a block.
const CONTEXT_LINES: usize = 15;

#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct BlockProposal {
    /// The block's position among the file's conflicts, from 0.
    pub index: usize,
    pub lines: Vec<String>,
    pub reason: String,
}

fn system(language: &str) -> String {
    format!(
        "You resolve git merge conflicts. For each conflict block you get the current side, \
the base (the text both sides started from) and the incoming side, with unchanged lines around it. \
Work out what each side meant to change relative to the base and write the text that keeps both \
intentions; when they truly contradict each other, prefer the incoming side's behaviour and say so. \
Keep the file's indentation and style, and never add conflict markers, comments about the merge or \
code fences. Reply only with one element per block asked for, in this form:\n\
<block index=\"N\">\n<resolution>\nthe merged lines, exactly as they go in the file\n</resolution>\n\
<reason>one short sentence on what you kept and why</reason>\n</block>\n\
An empty resolution means the block's lines are removed. Write the reasons in {language}."
    )
}

fn sides(repo: &Path) -> (&'static str, &'static str, Option<&'static str>) {
    match current_operation(repo) {
        // A rebase replays the user's commits onto the other branch.
        RepoOperation::Rebase => (
            "the branch being rebased onto (upstream)",
            "the commit being replayed (the developer's own change)",
            Some("REBASE_HEAD"),
        ),
        RepoOperation::CherryPick => (
            "the current branch",
            "the commit being cherry-picked",
            Some("CHERRY_PICK_HEAD"),
        ),
        RepoOperation::Revert => (
            "the current branch",
            "the revert of a commit",
            Some("REVERT_HEAD"),
        ),
        RepoOperation::Merge => (
            "the current branch",
            "the branch being merged",
            Some("MERGE_HEAD"),
        ),
        RepoOperation::Normal => ("the current branch", "the incoming changes", None),
    }
}

fn subject(repo: &Path, rev: &str) -> Option<String> {
    git_ok(repo, &["log", "-1", "--format=%s", rev, "--"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn tagged(tag: &str, lines: &[String]) -> String {
    let mut s = format!("<{tag}>\n");
    for l in lines {
        s += l;
        s.push('\n');
    }
    s + &format!("</{tag}>\n")
}

/// The prompt for `blocks` (indices among the file's conflicts) of `file`.
pub fn prompt(repo: &Path, file: &ConflictFile, blocks: &[usize]) -> Result<String, AppError> {
    if file.kind != ConflictKind::Text {
        return Err(AppError::Other(
            "Only text conflicts can be resolved this way".into(),
        ));
    }
    let (current, incoming, head) = sides(repo);
    let mut out = format!("<file>{}</file>\n", file.path);
    out += &format!("<current_side>{current}");
    if let Some(s) = subject(repo, "HEAD") {
        out += &format!(", last commit: {s}");
    }
    out += "</current_side>\n";
    out += &format!("<incoming_side>{incoming}");
    if let Some(s) = head.and_then(|h| subject(repo, h)) {
        out += &format!(", commit: {s}");
    }
    out += "</incoming_side>\n";

    let segs = &file.segments;
    let mut k = 0;
    let mut asked = 0;
    for (i, seg) in segs.iter().enumerate() {
        let ConflictSegment::Conflict { ours, base, theirs } = seg else {
            continue;
        };
        if blocks.contains(&k) {
            asked += 1;
            let before = match i.checked_sub(1).map(|j| &segs[j]) {
                Some(ConflictSegment::Common { lines }) => {
                    &lines[lines.len().saturating_sub(CONTEXT_LINES)..]
                }
                _ => &[][..],
            };
            let after = match segs.get(i + 1) {
                Some(ConflictSegment::Common { lines }) => &lines[..lines.len().min(CONTEXT_LINES)],
                _ => &[][..],
            };
            out += &format!("<conflict index=\"{}\">\n", k + 1);
            out += &tagged("lines_before", before);
            out += &tagged("current", ours);
            out += &tagged("base", base);
            out += &tagged("incoming", theirs);
            out += &tagged("lines_after", after);
            out += "</conflict>\n";
        }
        k += 1;
    }
    if asked == 0 {
        return Err(AppError::Other("No such conflict block".into()));
    }
    out += "Resolve each conflict above.";
    Ok(out)
}

pub fn task(
    repo: &Path,
    path: &str,
    blocks: &[usize],
    locale: Option<&str>,
    allow_large: bool,
) -> Result<Task, AppError> {
    let file = get_conflict(repo, path)?;
    let prompt = prompt(repo, &file, blocks)?;
    check_size(&prompt, allow_large)?;
    Ok(Task {
        system: system(locale.and_then(language_name).unwrap_or("English")),
        prompt,
        short: false,
    })
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let start = s.find(open)? + open.len();
    let end = start + s[start..].find(close)?;
    Some((&s[start..end], &s[end + close.len()..]))
}

/// The proposals in a reply, for the blocks asked for (from 0).
pub fn parse(reply: &str, blocks: &[usize]) -> Result<Vec<BlockProposal>, AppError> {
    let mut found = Vec::new();
    let mut rest = reply;
    while let Some(at) = rest.find("<block index=\"") {
        rest = &rest[at + "<block index=\"".len()..];
        let Some((num, after)) = rest.split_once('"') else {
            break;
        };
        let Some((body, after_block)) = between(after, ">", "</block>") else {
            break;
        };
        rest = after_block;
        let Some(index) = num
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
        else {
            continue;
        };
        if !blocks.contains(&index) || found.iter().any(|p: &BlockProposal| p.index == index) {
            continue;
        }
        let Some((text, _)) = between(body, "<resolution>", "</resolution>") else {
            continue;
        };
        let text = text.strip_prefix('\n').unwrap_or(text);
        let text = text.strip_suffix('\n').unwrap_or(text);
        let lines = if text.is_empty() {
            Vec::new()
        } else {
            text.split('\n')
                .map(|l| l.trim_end_matches('\r').to_string())
                .collect()
        };
        if lines
            .iter()
            .any(|l| l.starts_with("<<<<<<<") || l.starts_with(">>>>>>>"))
        {
            continue;
        }
        let reason = between(body, "<reason>", "</reason>")
            .map(|(r, _)| r.trim().to_string())
            .unwrap_or_default();
        found.push(BlockProposal {
            index,
            lines,
            reason,
        });
    }
    if found.is_empty() {
        return Err(ai_err(
            "ai-error",
            "The answer had no usable resolution. Try again or resolve by hand.",
        ));
    }
    found.sort_by_key(|p| p.index);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(
            out.status.success() || args[0] == "merge",
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A merge with two conflict blocks in a.txt.
    fn conflicted() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        git(p, &["init", "-q", "-b", "main"]);
        let body = |x: &str, y: &str| {
            let mut s = format!("top\n{x}\n");
            for i in 0..20 {
                s += &format!("mid{i}\n");
            }
            s + &format!("{y}\nbottom\n")
        };
        std::fs::write(p.join("a.txt"), body("x", "y")).unwrap();
        git(p, &["add", "."]);
        git(p, &["commit", "-qm", "base"]);
        git(p, &["checkout", "-qb", "feature"]);
        std::fs::write(p.join("a.txt"), body("x-feature", "y-feature")).unwrap();
        git(p, &["commit", "-qam", "feature change"]);
        git(p, &["checkout", "-q", "main"]);
        std::fs::write(p.join("a.txt"), body("x-main", "y-main")).unwrap();
        git(p, &["commit", "-qam", "main change"]);
        git(p, &["merge", "feature"]);
        dir
    }

    #[test]
    fn asks_about_the_chosen_blocks_with_their_context() {
        let dir = conflicted();
        let file = get_conflict(dir.path(), "a.txt").unwrap();
        let p = prompt(dir.path(), &file, &[1]).unwrap();
        assert!(p.contains("<file>a.txt</file>"));
        assert!(p.contains("the branch being merged, commit: feature change"));
        assert!(p.contains("last commit: main change"));
        assert!(p.contains("<conflict index=\"2\">"));
        assert!(!p.contains("<conflict index=\"1\">"));
        assert!(p.contains("<current>\ny-main\n</current>"));
        assert!(p.contains("<base>\ny\n</base>"));
        assert!(p.contains("<incoming>\ny-feature\n</incoming>"));
        assert!(p.contains("mid19\n</lines_before>"));
        // Only the nearest unchanged lines.
        assert!(!p.contains("mid4\n"));
        assert!(p.contains("<lines_after>\nbottom\n</lines_after>"));

        let all = prompt(dir.path(), &file, &[0, 1]).unwrap();
        assert!(all.contains("<conflict index=\"1\">") && all.contains("<conflict index=\"2\">"));
        assert!(prompt(dir.path(), &file, &[5]).is_err());

        let t = task(dir.path(), "a.txt", &[0], Some("es"), false).unwrap();
        assert!(t.system.contains("in Spanish"));
    }

    #[test]
    fn reads_proposals_from_the_reply() {
        let reply = "Sure.\n<block index=\"2\">\n<resolution>\ny-main\ny-feature\n</resolution>\n\
<reason>Keeps both.</reason>\n</block>\n\
<block index=\"1\">\n<resolution>\n</resolution>\n<reason>Both removed it.</reason>\n</block>\n\
<block index=\"7\">\n<resolution>\nnot asked\n</resolution>\n</block>\n";
        let p = parse(reply, &[0, 1]).unwrap();
        assert_eq!(
            p,
            vec![
                BlockProposal {
                    index: 0,
                    lines: vec![],
                    reason: "Both removed it.".into()
                },
                BlockProposal {
                    index: 1,
                    lines: vec!["y-main".into(), "y-feature".into()],
                    reason: "Keeps both.".into()
                },
            ]
        );
        // Markers in a proposal: not used.
        let bad = "<block index=\"1\"><resolution>\n<<<<<<< a\nx\n</resolution></block>";
        assert!(parse(bad, &[0]).is_err());
        assert!(parse("I can't help.", &[0])
            .unwrap_err()
            .to_string()
            .starts_with("ai-error"));
    }
}
