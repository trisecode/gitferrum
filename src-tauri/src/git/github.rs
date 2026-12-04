//! GitHub pull requests through the REST API.
//!
//! The token comes from the user's git credential store (what `git push`
//! over HTTPS already uses for github.com), so most users need no extra
//! sign-in. When there is none, or GitHub rejects it, the call fails with
//! "auth-required" and the app asks for a token; with `remember` it is
//! handed to the credential store so git and the next call can use it.

use crate::error::AppError;
use crate::git::network::{self, Credentials, NetOptions};
use crate::git::operation::git;
use crate::git::remote;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const API: &str = "https://api.github.com";
const HOST: &str = "github.com";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GithubRepo {
    pub owner: String,
    pub name: String,
    /// Local remote that points at it.
    pub remote: String,
}

/// owner and repository name from a github.com remote URL.
pub fn parse_github_url(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let at = url.find(HOST)?;
    // The host must stand alone: "github.com", not "notgithub.com".
    if at > 0 && !matches!(url.as_bytes()[at - 1], b'@' | b'/') {
        return None;
    }
    let rest = &url[at + HOST.len()..];
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('/'))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    if owner.is_empty() || name.is_empty() || name.contains('/') {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

/// The GitHub repository behind "origin", or else behind the first remote
/// that points at GitHub.
pub fn detect(repo: &Path) -> Option<GithubRepo> {
    let remotes = remote::list_remotes(repo).ok()?;
    let found: Vec<GithubRepo> = remotes
        .iter()
        .filter_map(|r| {
            parse_github_url(&r.fetch_url).map(|(owner, name)| GithubRepo {
                owner,
                name,
                remote: r.name.clone(),
            })
        })
        .collect();
    found
        .iter()
        .find(|r| r.remote == "origin")
        .or(found.first())
        .cloned()
}

/// Run `git credential <action>` for github.com without ever prompting.
fn credential(action: &str, input: &str) -> Option<String> {
    let mut child = Command::new("git")
        .args(["-c", "credential.interactive=false", "credential", action])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        // An askpass program would pop up its own dialog.
        .env("GIT_ASKPASS", "true")
        .env("SSH_ASKPASS", "true")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(input.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn stored_token() -> Option<String> {
    let out = credential("fill", &format!("protocol=https\nhost={HOST}\n\n"))?;
    out.lines()
        .find_map(|l| l.strip_prefix("password="))
        .map(str::to_string)
        .filter(|p| !p.is_empty())
}

fn remember(creds: &Credentials) {
    let input = format!(
        "protocol=https\nhost={HOST}\nusername={}\npassword={}\n\n",
        creds.username, creds.password
    );
    let _ = credential("approve", &input);
}

fn token(creds: Option<&Credentials>) -> Result<String, AppError> {
    match creds {
        Some(c) => Ok(c.password.clone()),
        None => stored_token().ok_or_else(|| AppError::Network {
            code: "auth-required",
            detail: format!("No GitHub token found for https://{HOST}"),
        }),
    }
}

fn client() -> Result<reqwest::Client, AppError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent("GitFerrum")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::Other(e.to_string()))
}

async fn request(
    method: reqwest::Method,
    path: &str,
    creds: Option<&Credentials>,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, AppError> {
    let token = token(creds)?;
    let client = client()?;
    let mut req = client
        .request(method, format!("{API}{path}"))
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| AppError::Network {
        code: "offline",
        detail: e.to_string(),
    })?;
    let status = resp.status();
    let value: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::Network {
            code: "auth-required",
            detail: format!("GitHub rejected the token for https://{HOST}"),
        });
    }
    if !status.is_success() {
        return Err(AppError::Git(format!(
            "GitHub: {}",
            api_message(&value, status.as_u16())
        )));
    }
    if let Some(c) = creds.filter(|c| c.remember) {
        remember(c);
    }
    Ok(value)
}

/// GitHub's error message, with the first validation error if any.
fn api_message(value: &serde_json::Value, status: u16) -> String {
    let msg = value["message"]
        .as_str()
        .unwrap_or("request failed")
        .to_string();
    let detail = value["errors"][0]["message"]
        .as_str()
        .or_else(|| value["errors"][0]["code"].as_str());
    match detail {
        Some(d) => format!("{msg} ({d})"),
        None => format!("{msg} [{status}]"),
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub draft: bool,
    pub author: String,
    pub head_ref: String,
    /// "owner/name" the head branch lives in (None if the fork was deleted).
    pub head_repo: Option<String>,
    /// The head branch is in this same repository (not a fork).
    pub same_repo: bool,
    pub base_ref: String,
    pub updated_at: String,
}

fn to_pull_request(v: &serde_json::Value, repo: &GithubRepo) -> PullRequest {
    let head_repo = v["head"]["repo"]["full_name"].as_str().map(str::to_string);
    let full = format!("{}/{}", repo.owner, repo.name);
    PullRequest {
        number: v["number"].as_u64().unwrap_or(0),
        title: v["title"].as_str().unwrap_or("").to_string(),
        html_url: v["html_url"].as_str().unwrap_or("").to_string(),
        draft: v["draft"].as_bool().unwrap_or(false),
        author: v["user"]["login"].as_str().unwrap_or("").to_string(),
        head_ref: v["head"]["ref"].as_str().unwrap_or("").to_string(),
        same_repo: head_repo
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(&full)),
        head_repo,
        base_ref: v["base"]["ref"].as_str().unwrap_or("").to_string(),
        updated_at: v["updated_at"].as_str().unwrap_or("").to_string(),
    }
}

fn require(repo: &Path) -> Result<GithubRepo, AppError> {
    detect(repo).ok_or_else(|| AppError::Other("This repository has no GitHub remote".into()))
}

pub async fn pull_requests(
    repo: &Path,
    creds: Option<Credentials>,
) -> Result<Vec<PullRequest>, AppError> {
    let gh = require(repo)?;
    let v = request(
        reqwest::Method::GET,
        &format!(
            "/repos/{}/{}/pulls?state=open&per_page=100&sort=updated&direction=desc",
            gh.owner, gh.name
        ),
        creds.as_ref(),
        None,
    )
    .await?;
    Ok(v.as_array()
        .map(|a| a.iter().map(|p| to_pull_request(p, &gh)).collect())
        .unwrap_or_default())
}

pub async fn default_branch(repo: &Path, creds: Option<Credentials>) -> Result<String, AppError> {
    let gh = require(repo)?;
    let v = request(
        reqwest::Method::GET,
        &format!("/repos/{}/{}", gh.owner, gh.name),
        creds.as_ref(),
        None,
    )
    .await?;
    Ok(v["default_branch"].as_str().unwrap_or("main").to_string())
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct NewPullRequest {
    pub title: String,
    pub body: String,
    pub head: String,
    pub base: String,
    pub draft: bool,
}

pub async fn create_pull_request(
    repo: &Path,
    pr: NewPullRequest,
    creds: Option<Credentials>,
) -> Result<PullRequest, AppError> {
    let gh = require(repo)?;
    let body = serde_json::json!({
        "title": pr.title, "body": pr.body, "head": pr.head, "base": pr.base, "draft": pr.draft,
    });
    let v = request(
        reqwest::Method::POST,
        &format!("/repos/{}/{}/pulls", gh.owner, gh.name),
        creds.as_ref(),
        Some(body),
    )
    .await?;
    Ok(to_pull_request(&v, &gh))
}

fn run(repo: &Path, args: &[&str]) -> Result<(), AppError> {
    let o = git(repo, args)?;
    if o.status.success() {
        Ok(())
    } else {
        Err(AppError::Git(
            String::from_utf8_lossy(&o.stderr).trim().to_string(),
        ))
    }
}

fn local_branch_exists(repo: &Path, name: &str) -> bool {
    git(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    )
    .map(|o| o.status.success())
    .unwrap_or(false)
}

/// Check out a pull request: its own branch when it lives in this
/// repository, a `pr/<number>` branch when it comes from a fork. An existing
/// local branch is fast-forwarded when possible and left as is otherwise.
/// Returns the branch name.
pub fn checkout_pull_request(
    repo: &Path,
    remote: &str,
    number: u64,
    head_ref: &str,
    same_repo: bool,
    opts: NetOptions,
) -> Result<String, AppError> {
    let (branch, tracking) = if same_repo {
        (head_ref.to_string(), format!("{remote}/{head_ref}"))
    } else {
        (format!("pr/{number}"), format!("{remote}/pr/{number}"))
    };
    let refspec = if same_repo {
        format!("+refs/heads/{head_ref}:refs/remotes/{remote}/{head_ref}")
    } else {
        format!("+refs/pull/{number}/head:refs/remotes/{remote}/pr/{number}")
    };
    let out = network::run(&["fetch", "--progress", remote, &refspec], Some(repo), opts)?;
    if !out.success {
        return Err(network::classify_failure(&out.stderr, "Fetch failed"));
    }
    if local_branch_exists(repo, &branch) {
        run(repo, &["checkout", "--quiet", &branch, "--"])?;
        let _ = run(repo, &["merge", "--ff-only", "--quiet", &tracking]);
    } else if same_repo {
        run(
            repo,
            &[
                "checkout", "--quiet", "--track", "-b", &branch, &tracking, "--",
            ],
        )?;
    } else {
        run(
            repo,
            &["checkout", "--quiet", "-b", &branch, &tracking, "--"],
        )?;
    }
    Ok(branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn parses_github_remote_urls() {
        let ok = Some(("me".to_string(), "repo".to_string()));
        assert_eq!(parse_github_url("https://github.com/me/repo.git"), ok);
        assert_eq!(parse_github_url("https://github.com/me/repo/"), ok);
        assert_eq!(parse_github_url("https://user@github.com/me/repo"), ok);
        assert_eq!(parse_github_url("git@github.com:me/repo.git"), ok);
        assert_eq!(parse_github_url("ssh://git@github.com/me/repo.git"), ok);
        assert_eq!(parse_github_url("https://gitlab.com/me/repo.git"), None);
        assert_eq!(parse_github_url("https://notgithub.com/me/repo"), None);
        assert_eq!(parse_github_url("https://github.com/me"), None);
        assert_eq!(parse_github_url("https://github.com/me/repo/tree/x"), None);
    }

    #[test]
    fn detects_origin_first() {
        let tmp = new_repo();
        let r = tmp.path();
        assert_eq!(detect(r), None);
        git_run(r, &["remote", "add", "fork", "git@github.com:me/repo.git"]);
        assert_eq!(detect(r).unwrap().remote, "fork");
        git_run(
            r,
            &["remote", "add", "origin", "https://github.com/org/repo"],
        );
        assert_eq!(
            detect(r).unwrap(),
            GithubRepo {
                owner: "org".into(),
                name: "repo".into(),
                remote: "origin".into()
            }
        );
        git_run(r, &["remote", "add", "lab", "https://gitlab.com/x/y"]);
        assert_eq!(detect(r).unwrap().remote, "origin");
    }

    #[test]
    fn checks_out_fork_and_same_repo_pull_requests() {
        let root = tempfile::tempdir().unwrap();
        let seed = new_repo();
        commit_file(seed.path(), "a.txt", "1\n", "first");
        git_run(seed.path(), &["checkout", "-q", "-b", "feature"]);
        commit_file(seed.path(), "f.txt", "f\n", "feature");
        let pr_head = git_run(seed.path(), &["rev-parse", "HEAD"]);
        // GitHub exposes a PR's head as refs/pull/<n>/head.
        git_run(seed.path(), &["update-ref", "refs/pull/7/head", &pr_head]);
        git_run(seed.path(), &["checkout", "-q", "main"]);

        let work = root.path().join("work");
        network::clone(&seed.path().to_string_lossy(), &work, NetOptions::default()).unwrap();

        let b = checkout_pull_request(&work, "origin", 7, "feature", false, NetOptions::default())
            .unwrap();
        assert_eq!(b, "pr/7");
        assert_eq!(git_run(&work, &["rev-parse", "HEAD"]), pr_head);

        let b = checkout_pull_request(&work, "origin", 7, "feature", true, NetOptions::default())
            .unwrap();
        assert_eq!(b, "feature");
        assert_eq!(
            git_run(&work, &["rev-parse", "--abbrev-ref", "feature@{u}"]),
            "origin/feature"
        );
        // A second checkout reuses the local branch.
        git_run(&work, &["checkout", "-q", "main"]);
        checkout_pull_request(&work, "origin", 7, "feature", true, NetOptions::default()).unwrap();
        assert_eq!(git_run(&work, &["branch", "--show-current"]), "feature");
    }

    /// Reaches the real API without credentials (run with --ignored).
    #[tokio::test]
    #[ignore]
    async fn tls_client_reaches_the_api() {
        let resp = client()
            .unwrap()
            .get(format!("{API}/zen"))
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success() || resp.status() == reqwest::StatusCode::FORBIDDEN);
    }

    #[test]
    fn maps_api_payloads() {
        let gh = GithubRepo {
            owner: "Org".into(),
            name: "repo".into(),
            remote: "origin".into(),
        };
        let v = serde_json::json!({
            "number": 12, "title": "Fix", "html_url": "https://github.com/org/repo/pull/12", "draft": true,
            "user": {"login": "ana"}, "updated_at": "2026-01-01T00:00:00Z",
            "head": {"ref": "fix", "repo": {"full_name": "org/repo"}}, "base": {"ref": "main"}
        });
        let pr = to_pull_request(&v, &gh);
        assert_eq!((pr.number, pr.draft, pr.same_repo), (12, true, true));
        assert_eq!(
            (
                pr.author.as_str(),
                pr.head_ref.as_str(),
                pr.base_ref.as_str()
            ),
            ("ana", "fix", "main")
        );
        let msg = api_message(
            &serde_json::json!({"message": "Validation Failed", "errors": [{"message": "A pull request already exists"}]}),
            422,
        );
        assert_eq!(msg, "Validation Failed (A pull request already exists)");
    }
}
