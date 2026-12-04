//! The reflog: where HEAD (or a branch) has been, to find lost commits.

use crate::error::AppError;
use crate::git::operation::git_ok;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReflogEntry {
    pub oid: String,
    pub short_oid: String,
    /// e.g. `HEAD@{3}`.
    pub selector: String,
    /// What moved the ref: commit, checkout, reset, rebase, merge, pull…
    pub action: String,
    /// The rest of the reflog message.
    pub message: String,
    pub timestamp: i64,
    /// Subject of the commit the ref pointed to.
    pub subject: String,
    /// No branch or tag still reaches this commit.
    pub unreachable: bool,
}

/// One reflog line formatted as `%H %h %gd %ct %gs %s` (unit separated).
pub fn parse_entry(line: &str) -> Option<ReflogEntry> {
    let f: Vec<&str> = line.split('\x1f').collect();
    if f.len() < 6 || f[0].is_empty() {
        return None;
    }
    let (action, message) = split_action(f[4]);
    Some(ReflogEntry {
        oid: f[0].to_string(),
        short_oid: f[1].to_string(),
        selector: f[2].to_string(),
        action,
        message,
        timestamp: f[3].parse().unwrap_or(0),
        subject: f[5].to_string(),
        unreachable: false,
    })
}

/// `commit (amend): fix` → ("commit (amend)", "fix"); `rebase (finish): …`.
fn split_action(gs: &str) -> (String, String) {
    match gs.split_once(": ") {
        Some((a, m)) => (a.trim().to_string(), m.trim().to_string()),
        None => (gs.trim().to_string(), String::new()),
    }
}

/// Newest first. `refname` defaults to HEAD.
pub fn reflog(
    repo_path: &Path,
    refname: Option<&str>,
    limit: usize,
) -> Result<Vec<ReflogEntry>, AppError> {
    let refname = refname.filter(|r| !r.is_empty()).unwrap_or("HEAD");
    let n = format!("-n{}", limit.max(1));
    let out = match git_ok(
        repo_path,
        &[
            "reflog",
            "show",
            &n,
            "--format=%H%x1f%h%x1f%gd%x1f%ct%x1f%gs%x1f%s",
            refname,
            "--",
        ],
    ) {
        Ok(out) => out,
        // A new repository has no reflog yet.
        Err(_) if git_ok(repo_path, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() => {
            return Ok(Vec::new())
        }
        Err(e) => return Err(e),
    };
    let mut entries: Vec<ReflogEntry> = out.lines().filter_map(parse_entry).collect();

    // Commits no branch, tag or remote branch reaches any more (the ones
    // worth recovering): those listed when walking from the entries while
    // excluding everything the refs reach.
    let mut distinct: Vec<&str> = entries.iter().map(|e| e.oid.as_str()).collect();
    distinct.sort_unstable();
    distinct.dedup();
    if !distinct.is_empty() {
        let mut args = vec!["rev-list"];
        args.extend(distinct.iter().copied());
        args.extend(["--not", "--branches", "--tags", "--remotes", "--"]);
        let lost: std::collections::HashSet<String> = git_ok(repo_path, &args)
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default();
        for e in &mut entries {
            e.unreachable = lost.contains(&e.oid);
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn parses_lines() {
        let e =
            parse_entry("abc\x1fab\x1fHEAD@{2}\x1f1700000000\x1fcommit (amend): fix it\x1ffix it")
                .unwrap();
        assert_eq!(e.action, "commit (amend)");
        assert_eq!(e.message, "fix it");
        assert_eq!(e.selector, "HEAD@{2}");
        assert_eq!(e.timestamp, 1_700_000_000);
        assert!(parse_entry("").is_none());
        let e = parse_entry("abc\x1fab\x1fHEAD@{0}\x1f1\x1freset: moving to HEAD~1\x1fs").unwrap();
        assert_eq!(
            (e.action.as_str(), e.message.as_str()),
            ("reset", "moving to HEAD~1")
        );
    }

    #[test]
    fn finds_a_commit_lost_by_reset() {
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        commit_file(r, "a.txt", "2\n", "lost work");
        let lost = run(r, &["rev-parse", "HEAD"]);
        run(r, &["reset", "-q", "--hard", "HEAD~1"]);

        let log = reflog(r, None, 50).unwrap();
        assert_eq!(log[0].action, "reset");
        assert_eq!(log[0].subject, "base");
        assert!(!log[0].unreachable);
        let entry = log.iter().find(|e| e.oid == lost).unwrap();
        assert_eq!(entry.subject, "lost work");
        assert_eq!(entry.action, "commit");
        assert!(entry.unreachable);

        // A branch's own reflog.
        let main = reflog(r, Some("main"), 50).unwrap();
        assert!(main[0].selector.starts_with("main@{"));
        assert_eq!(reflog(r, None, 1).unwrap().len(), 1);
    }

    #[test]
    fn empty_repository_has_no_reflog() {
        let tmp = new_repo();
        assert!(reflog(tmp.path(), None, 10).unwrap().is_empty());
    }
}
