//! Git Flow: feature branches off `develop`, releases off `develop` and
//! hotfixes off `main`, finished by merging them back (with a tag for
//! releases and hotfixes). Settings live in the same `gitflow.*` keys the
//! git-flow command line tool uses, so either can be used on a repository.
//!
//! Finishing is resumable: a step already done (merged, tagged) is skipped,
//! so after resolving a conflict and committing, finishing again goes on.

use crate::error::AppError;
use crate::types::PullResult;
use std::path::Path;
use std::process::{Command, Output};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlowConfig {
    /// The production branch ("main" or "master").
    pub main: String,
    pub develop: String,
    pub feature: String,
    pub release: String,
    pub hotfix: String,
    /// Put before a release or hotfix name to make its tag ("v" → v1.2.0).
    pub version_tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FlowState {
    pub initialized: bool,
    /// The settings, or suggested ones while not set up.
    pub config: FlowConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowKind {
    Feature,
    Release,
    Hotfix,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FinishResult {
    /// All steps done.
    pub done: bool,
    /// The tag made (or already there) for a release or hotfix.
    pub tag: Option<String>,
    /// Stopped merging into this branch on conflicts.
    pub conflict: Option<PullResult>,
    pub stopped_on: Option<String>,
}

fn git(repo: &Path, args: &[&str]) -> Result<Output, AppError> {
    Ok(Command::new("git").current_dir(repo).args(args).output()?)
}

fn ok(out: Output) -> Result<String, AppError> {
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

fn config_get(repo: &Path, key: &str) -> Option<String> {
    let out = git(repo, &["config", "--get", key]).ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success()).then_some(v)
}

fn has_branch(repo: &Path, name: &str) -> bool {
    git(
        repo,
        &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")],
    )
    .map(|o| o.status.success())
    .unwrap_or(false)
}

fn has_tag(repo: &Path, name: &str) -> bool {
    git(
        repo,
        &["rev-parse", "--verify", "-q", &format!("refs/tags/{name}")],
    )
    .map(|o| o.status.success())
    .unwrap_or(false)
}

fn is_ancestor(repo: &Path, a: &str, b: &str) -> bool {
    git(repo, &["merge-base", "--is-ancestor", a, b])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn valid_branch(repo: &Path, name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && git(repo, &["check-ref-format", "--branch", name])
            .map(|o| o.status.success())
            .unwrap_or(false)
}

pub fn state(repo: &Path) -> Result<FlowState, AppError> {
    let main = config_get(repo, "gitflow.branch.master");
    let develop = config_get(repo, "gitflow.branch.develop");
    let initialized =
        matches!((&main, &develop), (Some(m), Some(d)) if !m.is_empty() && !d.is_empty());
    let main = main.filter(|m| !m.is_empty()).unwrap_or_else(|| {
        ["main", "master", "trunk"]
            .into_iter()
            .find(|b| has_branch(repo, b))
            .unwrap_or("main")
            .to_string()
    });
    let prefix = |key: &str, default: &str| {
        config_get(repo, &format!("gitflow.prefix.{key}")).unwrap_or_else(|| default.to_string())
    };
    Ok(FlowState {
        initialized,
        config: FlowConfig {
            main,
            develop: develop
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "develop".into()),
            feature: prefix("feature", "feature/"),
            release: prefix("release", "release/"),
            hotfix: prefix("hotfix", "hotfix/"),
            version_tag: prefix("versiontag", ""),
        },
    })
}

/// Save the settings, creating `develop` from `main` when it is missing.
pub fn init(repo: &Path, config: &FlowConfig) -> Result<(), AppError> {
    let c = config;
    if !valid_branch(repo, &c.main) || !valid_branch(repo, &c.develop) || c.main == c.develop {
        return Err(AppError::Other("flow-bad-branches".into()));
    }
    let prefixes = [&c.feature, &c.release, &c.hotfix];
    if prefixes.iter().any(|p| p.trim().is_empty())
        || prefixes[0] == prefixes[1]
        || prefixes[0] == prefixes[2]
        || prefixes[1] == prefixes[2]
    {
        return Err(AppError::Other("flow-bad-prefixes".into()));
    }
    if !has_branch(repo, &c.main) {
        return Err(AppError::Other("flow-no-main".into()));
    }
    if !has_branch(repo, &c.develop) {
        ok(git(repo, &["branch", "--", &c.develop, &c.main])?)?;
    }
    for (key, value) in [
        ("gitflow.branch.master", &c.main),
        ("gitflow.branch.develop", &c.develop),
        ("gitflow.prefix.feature", &c.feature),
        ("gitflow.prefix.release", &c.release),
        ("gitflow.prefix.hotfix", &c.hotfix),
        ("gitflow.prefix.versiontag", &c.version_tag),
    ] {
        ok(git(repo, &["config", "--local", key, value.trim()])?)?;
    }
    Ok(())
}

fn configured(repo: &Path) -> Result<FlowConfig, AppError> {
    let s = state(repo)?;
    if !s.initialized {
        return Err(AppError::Other("flow-not-initialized".into()));
    }
    Ok(s.config)
}

/// The kind of a branch by its prefix, if it is a Git Flow branch.
fn kind_of(c: &FlowConfig, branch: &str) -> Option<(FlowKind, String)> {
    [
        (FlowKind::Feature, &c.feature),
        (FlowKind::Release, &c.release),
        (FlowKind::Hotfix, &c.hotfix),
    ]
    .into_iter()
    .find_map(|(k, p)| {
        branch
            .strip_prefix(p.as_str())
            .filter(|n| !n.is_empty())
            .map(|n| (k, n.to_string()))
    })
}

/// Start a branch of `kind` called `name` (the prefix is added) and check it out.
pub fn start(repo: &Path, kind: FlowKind, name: &str) -> Result<String, AppError> {
    let c = configured(repo)?;
    let name = name.trim();
    let (prefix, base) = match kind {
        FlowKind::Feature => (&c.feature, &c.develop),
        FlowKind::Release => (&c.release, &c.develop),
        FlowKind::Hotfix => (&c.hotfix, &c.main),
    };
    let branch = format!("{prefix}{name}");
    if name.is_empty() || !valid_branch(repo, &branch) {
        return Err(AppError::Other("flow-bad-name".into()));
    }
    if has_branch(repo, &branch) {
        return Err(AppError::Other("flow-exists".into()));
    }
    crate::git::actions::create_branch(repo, &branch, base, true)?;
    Ok(branch)
}

fn merge_into(repo: &Path, target: &str, branch: &str) -> Result<Option<PullResult>, AppError> {
    if is_ancestor(repo, branch, target) {
        return Ok(None);
    }
    crate::git::actions::checkout(repo, target)?;
    let out = git(
        repo,
        &[
            "merge",
            "--no-ff",
            "--no-edit",
            "-m",
            &format!("Merge branch '{branch}' into {target}"),
            branch,
        ],
    )?;
    if out.status.success() {
        return Ok(None);
    }
    let conflicts = ok(git(repo, &["diff", "--name-only", "--diff-filter=U"])?)?;
    if conflicts.is_empty() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(Some(PullResult {
        success: false,
        message: "Merge conflicts detected".into(),
        has_conflicts: true,
        conflict_files: conflicts.lines().map(str::to_string).collect(),
    }))
}

/// Finish `branch`: a feature merges into develop; a release or hotfix merges
/// into main, is tagged there, then merges into develop. The branch is then
/// deleted unless `keep`. Ends on develop.
pub fn finish(
    repo: &Path,
    branch: &str,
    tag_message: Option<&str>,
    keep: bool,
) -> Result<FinishResult, AppError> {
    let c = configured(repo)?;
    let Some((kind, name)) = kind_of(&c, branch) else {
        return Err(AppError::Other("flow-not-flow-branch".into()));
    };
    if !has_branch(repo, branch) {
        return Err(AppError::Other("flow-no-branch".into()));
    }
    if git(repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])?
        .status
        .success()
    {
        return Err(AppError::Other("flow-merge-in-progress".into()));
    }
    let dirty = ok(git(
        repo,
        &["status", "--porcelain", "--untracked-files=no"],
    )?)?;
    if !dirty.is_empty() {
        return Err(AppError::Other("flow-dirty".into()));
    }

    let stopped = |target: &str, conflict: PullResult, tag: Option<String>| FinishResult {
        done: false,
        tag,
        conflict: Some(conflict),
        stopped_on: Some(target.to_string()),
    };
    let mut tag = None;
    if kind != FlowKind::Feature {
        if let Some(conflict) = merge_into(repo, &c.main, branch)? {
            return Ok(stopped(&c.main, conflict, None));
        }
        let t = format!("{}{}", c.version_tag.trim(), name);
        if !has_tag(repo, &t) {
            let msg = tag_message
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or(&t);
            crate::git::actions::create_tag(repo, &t, &c.main, Some(msg), false)?;
        }
        tag = Some(t);
    }
    if let Some(conflict) = merge_into(repo, &c.develop, branch)? {
        return Ok(stopped(&c.develop, conflict, tag));
    }
    // Every step may have been skipped: still end on develop.
    let head = ok(git(repo, &["branch", "--show-current"])?)?;
    if head != c.develop {
        crate::git::actions::checkout(repo, &c.develop)?;
    }
    if !keep {
        crate::git::actions::delete_branch(repo, branch, false)?;
    }
    Ok(FinishResult {
        done: true,
        tag,
        conflict: None,
        stopped_on: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        run(p, &["init", "-q", "-b", "main"]);
        run(p, &["config", "user.name", "T"]);
        run(p, &["config", "user.email", "t@x.io"]);
        run(p, &["config", "commit.gpgsign", "false"]);
        std::fs::write(p.join("a.txt"), "a\n").unwrap();
        run(p, &["add", "."]);
        run(p, &["commit", "-q", "-m", "base"]);
        dir
    }

    fn commit(p: &Path, file: &str, body: &str, msg: &str) {
        std::fs::write(p.join(file), body).unwrap();
        run(p, &["add", "."]);
        run(p, &["commit", "-q", "-m", msg]);
    }

    fn defaults(p: &Path) -> FlowConfig {
        let mut c = state(p).unwrap().config;
        c.version_tag = "v".into();
        c
    }

    #[test]
    fn suggests_settings_then_saves_them_and_creates_develop() {
        let dir = repo();
        let p = dir.path();
        let s = state(p).unwrap();
        assert!(!s.initialized);
        assert_eq!(s.config.main, "main");
        assert_eq!(s.config.develop, "develop");
        assert_eq!(s.config.feature, "feature/");
        assert!(
            matches!(start(p, FlowKind::Feature, "x"), Err(AppError::Other(e)) if e == "flow-not-initialized")
        );

        let mut bad = s.config.clone();
        bad.release = "feature/".into();
        assert!(init(p, &bad).is_err());
        init(p, &defaults(p)).unwrap();
        let s = state(p).unwrap();
        assert!(s.initialized);
        assert_eq!(s.config.version_tag, "v");
        assert_eq!(
            run(p, &["rev-parse", "develop"]),
            run(p, &["rev-parse", "main"])
        );
    }

    #[test]
    fn starts_and_finishes_a_feature() {
        let dir = repo();
        let p = dir.path();
        init(p, &defaults(p)).unwrap();
        assert_eq!(
            start(p, FlowKind::Feature, "login").unwrap(),
            "feature/login"
        );
        assert_eq!(run(p, &["branch", "--show-current"]), "feature/login");
        assert!(
            matches!(start(p, FlowKind::Feature, "login"), Err(AppError::Other(e)) if e == "flow-exists")
        );
        commit(p, "f.txt", "f\n", "feature work");

        std::fs::write(p.join("a.txt"), "dirty\n").unwrap();
        assert!(
            matches!(finish(p, "feature/login", None, false), Err(AppError::Other(e)) if e == "flow-dirty")
        );
        run(p, &["checkout", "--", "a.txt"]);

        let r = finish(p, "feature/login", None, false).unwrap();
        assert!(r.done && r.tag.is_none());
        assert_eq!(run(p, &["branch", "--show-current"]), "develop");
        assert_eq!(
            run(p, &["log", "-1", "--format=%s"]),
            "Merge branch 'feature/login' into develop"
        );
        assert_eq!(run(p, &["branch", "--list", "feature/login"]), "");
        // main untouched
        assert_eq!(run(p, &["log", "-1", "--format=%s", "main"]), "base");
    }

    #[test]
    fn finishes_a_release_with_a_tag_and_resumes_after_a_conflict() {
        let dir = repo();
        let p = dir.path();
        init(p, &defaults(p)).unwrap();
        start(p, FlowKind::Release, "1.2.0").unwrap();
        commit(p, "a.txt", "release\n", "bump");
        // develop moves on and touches the same line.
        run(p, &["checkout", "-q", "develop"]);
        commit(p, "a.txt", "develop\n", "next");

        let r = finish(p, "release/1.2.0", Some("Release 1.2.0"), true).unwrap();
        assert!(!r.done);
        assert_eq!(r.tag.as_deref(), Some("v1.2.0"));
        assert_eq!(r.stopped_on.as_deref(), Some("develop"));
        assert_eq!(r.conflict.unwrap().conflict_files, vec!["a.txt"]);
        assert_eq!(
            run(p, &["tag", "-l", "--format=%(contents:subject)", "v1.2.0"]),
            "Release 1.2.0"
        );
        assert!(is_ancestor(p, "release/1.2.0", "main"));
        assert!(
            matches!(finish(p, "release/1.2.0", None, true), Err(AppError::Other(e)) if e == "flow-merge-in-progress")
        );

        // Resolve, commit, finish again: the rest is done, nothing twice.
        std::fs::write(p.join("a.txt"), "both\n").unwrap();
        run(p, &["add", "a.txt"]);
        run(p, &["commit", "-q", "--no-edit"]);
        let main_tip = run(p, &["rev-parse", "main"]);
        let r = finish(p, "release/1.2.0", None, false).unwrap();
        assert!(r.done);
        assert_eq!(run(p, &["rev-parse", "main"]), main_tip);
        assert_eq!(run(p, &["rev-parse", "v1.2.0^{commit}"]), main_tip);
        assert_eq!(run(p, &["branch", "--list", "release/1.2.0"]), "");
        assert_eq!(run(p, &["branch", "--show-current"]), "develop");
        assert!(
            matches!(finish(p, "develop", None, false), Err(AppError::Other(e)) if e == "flow-not-flow-branch")
        );
    }

    #[test]
    fn hotfix_starts_from_main() {
        let dir = repo();
        let p = dir.path();
        init(p, &defaults(p)).unwrap();
        run(p, &["checkout", "-q", "develop"]);
        commit(p, "d.txt", "d\n", "unreleased");
        start(p, FlowKind::Hotfix, "1.0.1").unwrap();
        assert_eq!(
            run(p, &["rev-parse", "HEAD"]),
            run(p, &["rev-parse", "main"])
        );
        commit(p, "h.txt", "h\n", "fix");
        let r = finish(p, "hotfix/1.0.1", None, false).unwrap();
        assert!(r.done);
        assert_eq!(r.tag.as_deref(), Some("v1.0.1"));
        // main got the fix but not develop's unreleased work.
        assert!(!run(p, &["log", "--format=%s", "main"]).contains("unreleased"));
        assert!(run(p, &["log", "--format=%s", "develop"]).contains("fix"));
    }
}
