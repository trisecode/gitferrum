//! `git bisect`: binary search through history for the commit that broke
//! something.

use crate::error::AppError;
use crate::git::operation::{git_dir, git_ok};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct BisectState {
    pub active: bool,
    /// Known bad commit (newest).
    pub bad: Option<String>,
    pub good: Vec<String>,
    pub skipped: Vec<String>,
    /// The commit checked out for testing.
    pub current: Option<String>,
    /// Commits left to test and roughly how many steps that takes.
    pub remaining: Option<u32>,
    pub steps: Option<u32>,
    /// The first bad commit, once found.
    pub culprit: Option<String>,
    /// Only skipped commits are left: the culprit is one of them.
    pub only_skipped_left: bool,
}

fn rev(repo: &Path, name: &str) -> Option<String> {
    git_ok(
        repo,
        &["rev-parse", "-q", "--verify", &format!("{name}^{{commit}}")],
    )
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
}

fn refs_under(repo: &Path, prefix: &str) -> Vec<String> {
    git_ok(repo, &["for-each-ref", "--format=%(objectname)", prefix])
        .map(|s| s.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// `# first bad commit: [<sha>] subject` from BISECT_LOG (newer git writes
/// `first 'bad' commit`, or the custom term in quotes).
pub fn culprit_from_log(log: &str) -> Option<String> {
    log.lines().rev().find_map(|l| {
        let rest = l.strip_prefix("# first ")?;
        let (_, after) = rest.split_once(" commit: [")?;
        Some(after.split(']').next()?.to_string())
    })
}

/// `bisect_nr=3\nbisect_steps=2` (from `rev-list --bisect-vars`).
fn parse_vars(vars: &str) -> (Option<u32>, Option<u32>) {
    let get = |key: &str| {
        vars.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .and_then(|v| v.trim().trim_matches('\'').parse().ok())
    };
    (get("bisect_nr"), get("bisect_steps"))
}

pub fn state(repo_path: &Path) -> Result<BisectState, AppError> {
    let dir = git_dir(repo_path)?;
    if !dir.join("BISECT_START").exists() {
        return Ok(BisectState::default());
    }
    let log = std::fs::read_to_string(dir.join("BISECT_LOG")).unwrap_or_default();
    let mut st = BisectState {
        active: true,
        bad: rev(repo_path, "refs/bisect/bad"),
        good: refs_under(repo_path, "refs/bisect/good-*"),
        skipped: refs_under(repo_path, "refs/bisect/skip-*"),
        current: rev(repo_path, "HEAD"),
        culprit: culprit_from_log(&log),
        only_skipped_left: log
            .lines()
            .last()
            .is_some_and(|l| l.starts_with("# only skipped commits left to test")),
        ..Default::default()
    };
    if st.culprit.is_none() && !st.only_skipped_left {
        if let (Some(bad), false) = (&st.bad, st.good.is_empty()) {
            let mut args = vec!["rev-list", "--bisect-vars", bad.as_str(), "--not"];
            args.extend(st.good.iter().map(String::as_str));
            if let Ok(vars) = git_ok(repo_path, &args) {
                (st.remaining, st.steps) = parse_vars(&vars);
            }
        }
    }
    Ok(st)
}

/// Starts bisecting. `bad` defaults to HEAD; with good commits given git
/// checks out the first commit to test right away.
pub fn start(
    repo_path: &Path,
    bad: Option<&str>,
    good: &[String],
) -> Result<BisectState, AppError> {
    let bad = bad.filter(|b| !b.is_empty()).unwrap_or("HEAD");
    let mut args = vec!["bisect", "start", bad];
    args.extend(good.iter().map(String::as_str));
    args.push("--");
    git_ok(repo_path, &args)?;
    state(repo_path)
}

/// Marks a commit (the one checked out when `rev` is None).
pub fn mark(repo_path: &Path, term: &str, rev: Option<&str>) -> Result<BisectState, AppError> {
    if !matches!(term, "good" | "bad" | "skip") {
        return Err(AppError::Other(format!("Unknown bisect term: {term}")));
    }
    let mut args = vec!["bisect", term];
    if let Some(r) = rev.filter(|r| !r.is_empty()) {
        args.push(r);
    }
    git_ok(repo_path, &args)?;
    state(repo_path)
}

/// Ends bisecting and goes back to where it started.
pub fn reset(repo_path: &Path) -> Result<(), AppError> {
    git_ok(repo_path, &["bisect", "reset"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run};

    #[test]
    fn parses_log_and_vars() {
        let log = "git bisect start\n# bad: [b] x\n# first bad commit: [abc123] broke it\n";
        assert_eq!(culprit_from_log(log).as_deref(), Some("abc123"));
        let log = "# first 'bad' commit: [def456] broke it\n# good: [x] y\n";
        assert_eq!(culprit_from_log(log).as_deref(), Some("def456"));
        assert_eq!(culprit_from_log("git bisect start\n"), None);
        assert_eq!(
            parse_vars("bisect_rev='x'\nbisect_nr=6\nbisect_good=2\nbisect_steps=3\n"),
            (Some(6), Some(3))
        );
    }

    /// c1..c8 where c5 introduces "bug".
    fn history() -> (tempfile::TempDir, Vec<String>) {
        let tmp = new_repo();
        let r = tmp.path();
        let mut oids = Vec::new();
        for i in 1..=8 {
            let content = if i >= 5 {
                format!("{i} bug\n")
            } else {
                format!("{i}\n")
            };
            commit_file(r, "a.txt", &content, &format!("c{i}"));
            oids.push(run(r, &["rev-parse", "HEAD"]));
        }
        (tmp, oids)
    }

    #[test]
    fn finds_the_first_bad_commit() {
        let (tmp, oids) = history();
        let r = tmp.path();
        assert!(!state(r).unwrap().active);

        let mut st = start(r, None, &[oids[0].clone()]).unwrap();
        assert!(st.active);
        assert_eq!(st.bad.as_deref(), Some(oids[7].as_str()));
        assert_eq!(st.good, vec![oids[0].clone()]);
        assert!(st.remaining.is_some() && st.steps.is_some());

        let mut guard = 0;
        while st.culprit.is_none() {
            let bugged = std::fs::read_to_string(r.join("a.txt"))
                .unwrap()
                .contains("bug");
            st = mark(r, if bugged { "bad" } else { "good" }, None).unwrap();
            guard += 1;
            assert!(guard < 10);
        }
        assert_eq!(st.culprit.as_deref(), Some(oids[4].as_str()));
        assert_eq!(st.remaining, None);

        reset(r).unwrap();
        assert!(!state(r).unwrap().active);
        assert_eq!(run(r, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    }

    #[test]
    fn skips_and_rejects_bad_input() {
        let (tmp, oids) = history();
        let r = tmp.path();
        start(r, Some(&oids[7]), &[oids[0].clone()]).unwrap();
        let st = mark(r, "skip", None).unwrap();
        assert_eq!(st.skipped.len(), 1);
        assert!(mark(r, "maybe", None).is_err());
        assert!(mark(r, "good", Some("not-a-rev")).is_err());
        reset(r).unwrap();
    }
}
