//! Managing remotes: list, add, rename, change URL, remove.

use crate::error::AppError;
use crate::git::operation::git;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

/// Parse `git remote -v`: "name<TAB>url (fetch|push)" per line.
pub fn parse_remotes(output: &str) -> Vec<RemoteInfo> {
    let mut remotes: Vec<RemoteInfo> = Vec::new();
    for line in output.lines() {
        let Some((name, rest)) = line.split_once('\t') else {
            continue;
        };
        let (url, kind) = match rest.rsplit_once(' ') {
            Some((url, kind)) => (url.to_string(), kind),
            None => (rest.to_string(), "(fetch)"),
        };
        let idx = match remotes.iter().position(|r| r.name == name) {
            Some(i) => i,
            None => {
                remotes.push(RemoteInfo {
                    name: name.to_string(),
                    fetch_url: String::new(),
                    push_url: String::new(),
                });
                remotes.len() - 1
            }
        };
        if kind == "(push)" {
            remotes[idx].push_url = url;
        } else {
            remotes[idx].fetch_url = url;
        }
    }
    remotes
}

fn ok(repo: &Path, args: &[&str]) -> Result<String, AppError> {
    let out = git(repo, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(AppError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

fn require(value: &str, what: &str) -> Result<(), AppError> {
    if value.trim().is_empty() {
        return Err(AppError::Other(format!("{what} is required")));
    }
    if value.starts_with('-') {
        return Err(AppError::Other(format!("Invalid {what}: {value}")));
    }
    Ok(())
}

pub fn list_remotes(repo: &Path) -> Result<Vec<RemoteInfo>, AppError> {
    Ok(parse_remotes(&ok(repo, &["remote", "-v"])?))
}

pub fn add_remote(repo: &Path, name: &str, url: &str) -> Result<(), AppError> {
    require(name, "Remote name")?;
    require(url, "URL")?;
    ok(repo, &["remote", "add", "--", name.trim(), url.trim()]).map(|_| ())
}

pub fn remove_remote(repo: &Path, name: &str) -> Result<(), AppError> {
    require(name, "Remote name")?;
    ok(repo, &["remote", "remove", "--", name]).map(|_| ())
}

pub fn rename_remote(repo: &Path, old: &str, new: &str) -> Result<(), AppError> {
    require(old, "Remote name")?;
    require(new, "Remote name")?;
    ok(repo, &["remote", "rename", "--", old, new.trim()]).map(|_| ())
}

/// Set the fetch URL; an empty or equal push URL keeps following it.
pub fn set_remote_url(
    repo: &Path,
    name: &str,
    fetch_url: &str,
    push_url: Option<&str>,
) -> Result<(), AppError> {
    require(name, "Remote name")?;
    require(fetch_url, "URL")?;
    ok(repo, &["remote", "set-url", "--", name, fetch_url.trim()])?;
    // Drop any separate push URL first, then set it again if one is wanted.
    let _ = git(
        repo,
        &["config", "--unset-all", &format!("remote.{name}.pushurl")],
    );
    if let Some(push) = push_url
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != fetch_url.trim())
    {
        require(push, "URL")?;
        ok(repo, &["remote", "set-url", "--push", "--", name, push])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::new_repo;

    #[test]
    fn parses_remote_listing() {
        let out = "origin\tgit@github.com:me/a.git (fetch)\norigin\thttps://github.com/me/a.git (push)\nup\t/tmp/x y (fetch)\nup\t/tmp/x y (push)\n";
        assert_eq!(
            parse_remotes(out),
            vec![
                RemoteInfo {
                    name: "origin".into(),
                    fetch_url: "git@github.com:me/a.git".into(),
                    push_url: "https://github.com/me/a.git".into()
                },
                RemoteInfo {
                    name: "up".into(),
                    fetch_url: "/tmp/x y".into(),
                    push_url: "/tmp/x y".into()
                },
            ]
        );
    }

    #[test]
    fn add_rename_set_url_remove() {
        let repo = new_repo();
        let r = repo.path();
        add_remote(r, "origin", "https://example.com/a.git").unwrap();
        assert!(add_remote(r, "origin", "https://example.com/b.git").is_err());
        assert!(add_remote(r, "--bad", "x").is_err());

        rename_remote(r, "origin", "upstream").unwrap();
        set_remote_url(
            r,
            "upstream",
            "https://example.com/c.git",
            Some("git@example.com:c.git"),
        )
        .unwrap();
        let remotes = list_remotes(r).unwrap();
        assert_eq!(remotes.len(), 1);
        assert_eq!(remotes[0].name, "upstream");
        assert_eq!(remotes[0].fetch_url, "https://example.com/c.git");
        assert_eq!(remotes[0].push_url, "git@example.com:c.git");

        // Clearing the push URL makes it follow the fetch URL again.
        set_remote_url(r, "upstream", "https://example.com/d.git", None).unwrap();
        assert_eq!(
            list_remotes(r).unwrap()[0].push_url,
            "https://example.com/d.git"
        );

        remove_remote(r, "upstream").unwrap();
        assert!(list_remotes(r).unwrap().is_empty());
    }
}
