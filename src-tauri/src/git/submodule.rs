//! Submodules: other repositories pinned at a commit inside this one.

use crate::error::AppError;
use crate::git::operation::{git_dir, git_ok};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Submodule {
    pub name: String,
    pub path: String,
    pub url: String,
    pub branch: Option<String>,
    /// Commit checked out (or recorded, when not initialized).
    pub head: Option<String>,
    /// "ok", "uninitialized", "modified" (checked-out commit differs from
    /// the one recorded) or "conflict".
    pub status: String,
    /// Has uncommitted changes of its own.
    pub dirty: bool,
}

/// `git submodule status` → path → (status, commit).
pub fn parse_status(text: &str) -> HashMap<String, (String, String)> {
    text.lines()
        .filter(|l| l.len() > 2)
        .filter_map(|l| {
            let (flag, rest) = l.split_at(1);
            let mut parts = rest.split_whitespace();
            let oid = parts.next()?.to_string();
            let path = parts.next()?.to_string();
            let status = match flag {
                "-" => "uninitialized",
                "+" => "modified",
                "U" => "conflict",
                _ => "ok",
            };
            Some((path, (status.to_string(), oid)))
        })
        .collect()
}

fn gitmodules(repo: &Path, args: &[&str]) -> Option<String> {
    let mut all = vec!["config", "-f", ".gitmodules"];
    all.extend_from_slice(args);
    git_ok(repo, &all)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn list(repo_path: &Path) -> Result<Vec<Submodule>, AppError> {
    if !repo_path.join(".gitmodules").exists() {
        return Ok(Vec::new());
    }
    let paths =
        gitmodules(repo_path, &["--get-regexp", r"^submodule\..*\.path$"]).unwrap_or_default();
    let status = git_ok(repo_path, &["--no-optional-locks", "submodule", "status"])
        .map(|s| parse_status(&s))
        .unwrap_or_default();

    let mut out = Vec::new();
    for line in paths.lines() {
        let Some((key, path)) = line.split_once(' ') else {
            continue;
        };
        let Some(name) = key
            .strip_prefix("submodule.")
            .and_then(|k| k.strip_suffix(".path"))
        else {
            continue;
        };
        let get =
            |field: &str| gitmodules(repo_path, &["--get", &format!("submodule.{name}.{field}")]);
        let (st, head) = status
            .get(path)
            .cloned()
            .map(|(s, h)| (s, Some(h)))
            .unwrap_or(("uninitialized".into(), None));
        let dirty = st != "uninitialized"
            && git_ok(
                &repo_path.join(path),
                &[
                    "--no-optional-locks",
                    "status",
                    "--porcelain",
                    "--ignore-submodules=dirty",
                ],
            )
            .is_ok_and(|s| !s.trim().is_empty());
        out.push(Submodule {
            name: name.to_string(),
            path: path.to_string(),
            url: get("url").unwrap_or_default(),
            branch: get("branch"),
            head,
            status: st,
            dirty,
        });
    }
    Ok(out)
}

fn run(repo: &Path, config: &[&str], args: &[&str]) -> Result<(), AppError> {
    let mut all: Vec<&str> = config.to_vec();
    all.extend_from_slice(args);
    git_ok(repo, &all).map(|_| ())
}

/// Clones / checks out submodules at their recorded commits (all when
/// `paths` is empty), recursively.
pub fn update(repo_path: &Path, paths: &[String]) -> Result<(), AppError> {
    update_with(repo_path, &[], paths)
}

fn update_with(repo: &Path, config: &[&str], paths: &[String]) -> Result<(), AppError> {
    let mut args = vec!["submodule", "update", "--init", "--recursive", "--"];
    args.extend(paths.iter().map(String::as_str));
    run(repo, config, &args)
}

/// Copies URLs from .gitmodules into the config (after a URL changed).
pub fn sync(repo_path: &Path) -> Result<(), AppError> {
    run(repo_path, &[], &["submodule", "sync", "--recursive"])
}

pub fn add(repo_path: &Path, url: &str, path: &str, branch: Option<&str>) -> Result<(), AppError> {
    add_with(repo_path, &[], url, path, branch)
}

fn add_with(
    repo: &Path,
    config: &[&str],
    url: &str,
    path: &str,
    branch: Option<&str>,
) -> Result<(), AppError> {
    if url.trim().is_empty() || path.trim().is_empty() {
        return Err(AppError::Other("A submodule needs a URL and a path".into()));
    }
    let mut args = vec!["submodule", "add"];
    if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
        args.extend(["-b", b]);
    }
    args.extend(["--", url, path]);
    run(repo, config, &args)
}

/// Removes a submodule: its checkout, its entry in .gitmodules and the
/// index, and its cloned repository under .git/modules. Staged, ready to commit.
pub fn remove(repo_path: &Path, path: &str) -> Result<(), AppError> {
    let name = list(repo_path)?
        .into_iter()
        .find(|s| s.path == path)
        .map(|s| s.name)
        .ok_or_else(|| AppError::Other(format!("No submodule at {path}")))?;
    run(repo_path, &[], &["submodule", "deinit", "-f", "--", path])?;
    run(repo_path, &[], &["rm", "-f", "-q", "--", path])?;
    let modules = git_dir(repo_path)?.join("modules").join(&name);
    if modules.exists() {
        std::fs::remove_dir_all(modules)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git};

    const FILE: &[&str] = &["-c", "protocol.file.allow=always"];

    #[test]
    fn parses_status() {
        let s = parse_status(
            " aaa lib/one (v1.0)\n-bbb lib/two\n+ccc lib/three (heads/main)\nUddd lib/four\n",
        );
        assert_eq!(s["lib/one"], ("ok".into(), "aaa".into()));
        assert_eq!(s["lib/two"].0, "uninitialized");
        assert_eq!(s["lib/three"].0, "modified");
        assert_eq!(s["lib/four"].0, "conflict");
    }

    #[test]
    fn adds_lists_updates_and_removes() {
        let lib = new_repo();
        commit_file(lib.path(), "lib.txt", "1\n", "lib v1");
        let lib_v1 = git(lib.path(), &["rev-parse", "HEAD"]);
        let url = lib.path().to_str().unwrap();

        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        assert!(list(r).unwrap().is_empty());

        add_with(r, FILE, url, "vendor/lib", None).unwrap();
        git(r, &["commit", "-q", "-m", "add lib"]);
        let subs = list(r).unwrap();
        assert_eq!(subs.len(), 1);
        let s = &subs[0];
        assert_eq!(
            (s.name.as_str(), s.path.as_str(), s.url.as_str()),
            ("vendor/lib", "vendor/lib", url)
        );
        assert_eq!(s.status, "ok");
        assert_eq!(s.head.as_deref(), Some(lib_v1.as_str()));
        assert!(!s.dirty);

        // Changes inside it, then a different commit checked out.
        std::fs::write(r.join("vendor/lib/lib.txt"), "edited\n").unwrap();
        assert!(list(r).unwrap()[0].dirty);
        git(&r.join("vendor/lib"), &["checkout", "-q", "--", "lib.txt"]);
        commit_file(&r.join("vendor/lib"), "lib.txt", "2\n", "lib v2");
        assert_eq!(list(r).unwrap()[0].status, "modified");

        // Update puts the recorded commit back.
        update_with(r, FILE, &[]).unwrap();
        let s = &list(r).unwrap()[0];
        assert_eq!(s.status, "ok");
        assert_eq!(s.head.as_deref(), Some(lib_v1.as_str()));

        remove(r, "vendor/lib").unwrap();
        assert!(!r.join("vendor/lib").exists());
        assert!(!git_dir(r).unwrap().join("modules/vendor/lib").exists());
        assert!(list(r).unwrap().is_empty());
        assert!(remove(r, "vendor/lib").is_err());
    }

    #[test]
    fn clone_without_init_shows_uninitialized() {
        let lib = new_repo();
        commit_file(lib.path(), "lib.txt", "1\n", "lib v1");
        let parent = new_repo();
        let p = parent.path();
        commit_file(p, "a.txt", "1\n", "base");
        add_with(p, FILE, lib.path().to_str().unwrap(), "lib", Some("main")).unwrap();
        git(p, &["commit", "-q", "-m", "add lib"]);

        let dest = tempfile::tempdir().unwrap();
        let clone = dest.path().join("c");
        git(dest.path(), &["clone", "-q", p.to_str().unwrap(), "c"]);
        let s = &list(&clone).unwrap()[0];
        assert_eq!(s.status, "uninitialized");
        assert_eq!(s.branch.as_deref(), Some("main"));

        update_with(&clone, FILE, &["lib".to_string()]).unwrap();
        assert_eq!(list(&clone).unwrap()[0].status, "ok");
        sync(&clone).unwrap();
    }
}
