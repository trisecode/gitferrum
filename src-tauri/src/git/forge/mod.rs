//! Hosting services ("forges"): GitHub, GitLab, Bitbucket Cloud and Azure
//! DevOps.
//!
//! One set of operations — pull / merge requests, CI status, reviews,
//! comments, issues — with a module per service mapping its REST API onto
//! the shared types below.
//!
//! The token comes from the user's git credential store for the service's
//! host (what `git push` over HTTPS already uses), so most users need no
//! extra sign-in. Without one, or when it is rejected, calls fail with
//! "auth-required" and the app asks; with `remember` the credentials are
//! handed to the store.

mod azure;
mod bitbucket;
mod github;
mod gitlab;

use crate::error::AppError;
use crate::git::network::{self, Credentials, NetOptions};
use crate::git::operation::git;
use crate::git::remote;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    Github,
    Gitlab,
    Bitbucket,
    Azure,
}

/// A repository on a hosting service, found from a remote URL.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ForgeRepo {
    pub kind: ForgeKind,
    pub host: String,
    /// Owner, group path (GitLab subgroups: "a/b"), workspace, or
    /// "organization/project" (Azure DevOps).
    pub owner: String,
    pub name: String,
    /// Local remote that points at it.
    pub remote: String,
    pub web_url: String,
    /// REST API root.
    #[serde(skip)]
    pub api: String,
}

impl ForgeRepo {
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// host and path ("owner/name" or "group/sub/name") from a remote URL.
pub fn split_remote_url(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((_, r)) => r,
        // scp-like: [user@]host:path
        None => {
            let (host, path) = url.split_once(':')?;
            return finish(host, path);
        }
    };
    let (host, path) = rest.split_once('/')?;
    finish(host, path)
}

fn finish(host: &str, path: &str) -> Option<(String, String)> {
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.to_lowercase();
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() || !path.contains('/') || path.split('/').any(str::is_empty) {
        return None;
    }
    Some((host, path.to_string()))
}

/// Which service a host is (GitLab also when self-hosted on a "gitlab" host).
pub fn kind_of(host: &str) -> Option<ForgeKind> {
    match host {
        "github.com" => Some(ForgeKind::Github),
        "bitbucket.org" => Some(ForgeKind::Bitbucket),
        "gitlab.com" => Some(ForgeKind::Gitlab),
        "dev.azure.com" | "ssh.dev.azure.com" => Some(ForgeKind::Azure),
        h if h.ends_with(".visualstudio.com") => Some(ForgeKind::Azure),
        h if h.split('.').any(|label| label == "gitlab") => Some(ForgeKind::Gitlab),
        _ => None,
    }
}

/// "%20" and the like in a URL path segment.
fn decode(segment: &str) -> String {
    let b = segment.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// (organization, project, repository) of an Azure DevOps remote:
/// https://dev.azure.com/org/project/_git/repo,
/// git@ssh.dev.azure.com:v3/org/project/repo,
/// https://org.visualstudio.com[/DefaultCollection]/project/_git/repo,
/// org@vs-ssh.visualstudio.com:v3/org/project/repo.
fn azure_parts(host: &str, path: &str) -> Option<(String, String, String)> {
    let parts: Vec<String> = path.split('/').map(decode).collect();
    let p: Vec<&str> = parts.iter().map(String::as_str).collect();
    match p.as_slice() {
        ["v3", org, project, repo] => {
            Some((org.to_string(), project.to_string(), repo.to_string()))
        }
        [org, project, "_git", repo] if host == "dev.azure.com" => {
            Some((org.to_string(), project.to_string(), repo.to_string()))
        }
        [.., project, "_git", repo] if host.ends_with(".visualstudio.com") => {
            let org = host.strip_suffix(".visualstudio.com")?;
            Some((org.to_string(), project.to_string(), repo.to_string()))
        }
        _ => None,
    }
}

fn parse_azure(host: &str, path: &str, remote: &str) -> Option<ForgeRepo> {
    let (org, project, name) = azure_parts(host, path)?;
    let root = format!("https://dev.azure.com/{org}");
    let enc = |s: &str| s.replace('%', "%25").replace(' ', "%20");
    Some(ForgeRepo {
        kind: ForgeKind::Azure,
        host: "dev.azure.com".into(),
        web_url: format!("{root}/{}/_git/{}", enc(&project), enc(&name)),
        owner: format!("{org}/{project}"),
        name,
        remote: remote.to_string(),
        api: api_override().unwrap_or(root),
    })
}

pub fn parse_remote(url: &str, remote: &str) -> Option<ForgeRepo> {
    let (host, path) = split_remote_url(url)?;
    let kind = kind_of(&host)
        .or_else(|| (host == "vs-ssh.visualstudio.com").then_some(ForgeKind::Azure))?;
    if kind == ForgeKind::Azure {
        return parse_azure(&host, &path, remote);
    }
    let (owner, name) = path.rsplit_once('/')?;
    // GitHub and Bitbucket paths are exactly owner/name.
    if kind != ForgeKind::Gitlab && owner.contains('/') {
        return None;
    }
    let api = match kind {
        ForgeKind::Github => "https://api.github.com".to_string(),
        ForgeKind::Gitlab => format!("https://{host}/api/v4"),
        ForgeKind::Bitbucket => "https://api.bitbucket.org/2.0".to_string(),
        ForgeKind::Azure => return None,
    };
    Some(ForgeRepo {
        kind,
        web_url: format!("https://{host}/{owner}/{name}"),
        host,
        owner: owner.to_string(),
        name: name.to_string(),
        remote: remote.to_string(),
        api: api_override().unwrap_or(api),
    })
}

/// The e2e bridge points every service at a local mock.
#[cfg(feature = "e2e")]
fn api_override() -> Option<String> {
    std::env::var("GITFERRUM_FORGE_API").ok()
}
#[cfg(not(feature = "e2e"))]
fn api_override() -> Option<String> {
    None
}

/// The hosted repository behind "origin", or else the first remote on a
/// known service.
pub fn detect(repo: &Path) -> Option<ForgeRepo> {
    let remotes = remote::list_remotes(repo).ok()?;
    let found: Vec<ForgeRepo> = remotes
        .iter()
        .filter_map(|r| parse_remote(&r.fetch_url, &r.name))
        .collect();
    found
        .iter()
        .find(|r| r.remote == "origin")
        .or(found.first())
        .cloned()
}

fn require(repo: &Path) -> Result<ForgeRepo, AppError> {
    detect(repo).ok_or_else(|| {
        AppError::Other("This repository has no GitHub, GitLab or Bitbucket remote".into())
    })
}

// ─── Credentials ───

/// Run `git credential <action>` without ever prompting.
pub(crate) fn credential(action: &str, input: &str) -> Option<String> {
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

/// What the credential store is asked: the host, and for Azure DevOps the
/// organization as path (git drops it unless credential.useHttpPath is set,
/// which Git Credential Manager does for dev.azure.com).
fn credential_target(repo: &ForgeRepo) -> String {
    let mut s = format!("protocol=https\nhost={}\n", repo.host);
    if repo.kind == ForgeKind::Azure {
        if let Some((org, _)) = repo.owner.split_once('/') {
            s.push_str(&format!("path={org}\n"));
        }
    }
    s
}

fn stored_credentials(repo: &ForgeRepo) -> Option<Credentials> {
    #[cfg(feature = "e2e")]
    if let Ok(token) = std::env::var("GITFERRUM_FORGE_TOKEN") {
        return Some(Credentials {
            username: String::new(),
            password: token,
            remember: false,
        });
    }
    let out = credential("fill", &format!("{}\n", credential_target(repo)))?;
    let field = |k: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(k))
            .map(str::to_string)
            .unwrap_or_default()
    };
    let password = field("password=");
    (!password.is_empty()).then(|| Credentials {
        username: field("username="),
        password,
        remember: false,
    })
}

fn remember(repo: &ForgeRepo, creds: &Credentials) {
    let input = format!(
        "{}username={}\npassword={}\n\n",
        credential_target(repo),
        creds.username,
        creds.password
    );
    let _ = credential("approve", &input);
}

#[derive(Debug, Clone, PartialEq)]
enum Auth {
    Bearer(String),
    Basic(String, String),
}

/// Bitbucket app passwords go with the account name (Basic); tokens, and
/// GitHub / GitLab personal access tokens, as Bearer. Azure DevOps takes a
/// personal access token as a Basic password, and an OAuth token (what Git
/// Credential Manager may keep, a JWT) as Bearer.
fn auth_for(kind: ForgeKind, creds: &Credentials) -> Auth {
    let user = creds.username.trim();
    if kind == ForgeKind::Azure {
        return if creds.password.starts_with("eyJ") {
            Auth::Bearer(creds.password.clone())
        } else {
            Auth::Basic(user.to_string(), creds.password.clone())
        };
    }
    if kind == ForgeKind::Bitbucket && !user.is_empty() && user != "x-token-auth" {
        Auth::Basic(user.to_string(), creds.password.clone())
    } else {
        Auth::Bearer(creds.password.clone())
    }
}

fn service_name(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::Github => "GitHub",
        ForgeKind::Gitlab => "GitLab",
        ForgeKind::Bitbucket => "Bitbucket",
        ForgeKind::Azure => "Azure DevOps",
    }
}

// ─── HTTP ───

/// One authenticated session against a repository's API.
pub(crate) struct Api {
    pub repo: ForgeRepo,
    creds: Credentials,
    remember: bool,
}

impl Api {
    pub fn new(repo: ForgeRepo, creds: Option<Credentials>) -> Result<Self, AppError> {
        let remember = creds.as_ref().is_some_and(|c| c.remember);
        let creds = match creds {
            Some(c) => c,
            None => stored_credentials(&repo).ok_or_else(|| AppError::Network {
                code: "auth-required",
                detail: format!(
                    "No {} token found for https://{}",
                    service_name(repo.kind),
                    repo.host
                ),
            })?,
        };
        Ok(Api {
            repo,
            creds,
            remember,
        })
    }

    pub async fn get(&self, path: &str) -> Result<serde_json::Value, AppError> {
        self.send(reqwest::Method::GET, path, None).await
    }

    pub async fn post(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }

    pub async fn put(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.send(reqwest::Method::PUT, path, Some(body)).await
    }

    /// Like `get`, but a 404 is `None` (a feature turned off, e.g. issues).
    pub async fn get_optional(&self, path: &str) -> Result<Option<serde_json::Value>, AppError> {
        match self.get(path).await {
            Ok(v) => Ok(Some(v)),
            Err(AppError::Git(msg)) if msg.ends_with("[404]") => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, AppError> {
        let client = client()?;
        let mut req = client.request(method, format!("{}{path}", self.repo.api));
        req = match auth_for(self.repo.kind, &self.creds) {
            Auth::Bearer(t) => req.bearer_auth(t),
            Auth::Basic(u, p) => req.basic_auth(u, Some(p)),
        };
        if self.repo.kind == ForgeKind::Github {
            req = req
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28");
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.map_err(|e| AppError::Network {
            code: "offline",
            detail: e.to_string(),
        })?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let value: serde_json::Value =
            serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AppError::Network {
                code: "auth-required",
                detail: format!(
                    "{} rejected the token for https://{}",
                    service_name(self.repo.kind),
                    self.repo.host
                ),
            });
        }
        if !status.is_success() {
            return Err(AppError::Git(format!(
                "{}: {}",
                service_name(self.repo.kind),
                api_message(&value, status.as_u16())
            )));
        }
        if self.remember {
            remember(&self.repo, &self.creds);
        }
        Ok(value)
    }
}

pub(crate) fn client() -> Result<reqwest::Client, AppError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent("GitFerrum")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::Other(e.to_string()))
}

/// The service's error message (GitHub, GitLab and Bitbucket shapes), with
/// the status code appended.
pub fn api_message(value: &serde_json::Value, status: u16) -> String {
    let msg = value["message"]
        .as_str()
        .map(str::to_string)
        .or_else(|| value["error"]["message"].as_str().map(str::to_string))
        .or_else(|| value["error"].as_str().map(str::to_string))
        // GitLab validation errors: {"message": {"field": ["is bad"]}}
        .or_else(|| {
            value["message"].as_object().map(|o| {
                o.iter()
                    .map(|(k, v)| format!("{k} {}", v[0].as_str().unwrap_or("")))
                    .collect::<Vec<_>>()
                    .join("; ")
            })
        })
        .unwrap_or_else(|| "request failed".into());
    let detail = value["errors"][0]["message"]
        .as_str()
        .or_else(|| value["errors"][0]["code"].as_str());
    match detail {
        Some(d) => format!("{msg} ({d}) [{status}]"),
        None => format!("{msg} [{status}]"),
    }
}

// ─── Shared types ───

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub draft: bool,
    pub author: String,
    pub head_ref: String,
    /// Head commit, when the service says.
    pub head_sha: Option<String>,
    /// "owner/name" the head branch lives in (None if unknown / deleted).
    pub head_repo: Option<String>,
    /// The head branch is in this same repository (not a fork).
    pub same_repo: bool,
    pub base_ref: String,
    pub updated_at: String,
    /// Who is asked to review it (logins / usernames).
    #[serde(default)]
    pub reviewers: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct NewPullRequest {
    pub title: String,
    pub body: String,
    pub head: String,
    pub base: String,
    pub draft: bool,
}

/// success | failure | pending | neutral (skipped, cancelled…) | none
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Check {
    pub name: String,
    pub state: String,
    pub url: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CiStatus {
    /// The worst state of its checks ("none" without checks).
    pub state: String,
    pub checks: Vec<Check>,
}

/// Overall state: any failure fails, else anything running is pending,
/// else success if any succeeded, else neutral.
pub fn combine(checks: Vec<Check>) -> CiStatus {
    let has = |s: &str| checks.iter().any(|c| c.state == s);
    let state = if checks.is_empty() {
        "none"
    } else if has("failure") {
        "failure"
    } else if has("pending") {
        "pending"
    } else if has("success") {
        "success"
    } else {
        "neutral"
    };
    CiStatus {
        state: state.into(),
        checks,
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PrFile {
    pub path: String,
    /// added | modified | removed | renamed
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Review {
    pub author: String,
    /// approved | changes_requested | commented
    pub state: String,
    pub body: String,
    pub submitted_at: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Comment {
    pub author: String,
    pub body: String,
    pub created_at: String,
    /// Set for comments on a line of a file.
    pub path: Option<String>,
    pub line: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PrDetail {
    pub pr: PullRequest,
    pub body: String,
    /// open | merged | closed
    pub state: String,
    pub files: Vec<PrFile>,
    pub reviews: Vec<Review>,
    pub comments: Vec<Comment>,
    pub ci: CiStatus,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub author: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewEvent {
    Approve,
    RequestChanges,
    Comment,
}

pub(crate) fn s(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

// ─── Operations ───

fn api(repo: &Path, creds: Option<Credentials>) -> Result<Api, AppError> {
    Api::new(require(repo)?, creds)
}

pub async fn pull_requests(
    repo: &Path,
    creds: Option<Credentials>,
) -> Result<Vec<PullRequest>, AppError> {
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::pull_requests(&api).await,
        ForgeKind::Gitlab => gitlab::pull_requests(&api).await,
        ForgeKind::Bitbucket => bitbucket::pull_requests(&api).await,
        ForgeKind::Azure => azure::pull_requests(&api).await,
    }
}

pub async fn default_branch(repo: &Path, creds: Option<Credentials>) -> Result<String, AppError> {
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::default_branch(&api).await,
        ForgeKind::Gitlab => gitlab::default_branch(&api).await,
        ForgeKind::Bitbucket => bitbucket::default_branch(&api).await,
        ForgeKind::Azure => azure::default_branch(&api).await,
    }
}

pub async fn create_pull_request(
    repo: &Path,
    pr: NewPullRequest,
    creds: Option<Credentials>,
) -> Result<PullRequest, AppError> {
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::create_pull_request(&api, &pr).await,
        ForgeKind::Gitlab => gitlab::create_pull_request(&api, &pr).await,
        ForgeKind::Bitbucket => bitbucket::create_pull_request(&api, &pr).await,
        ForgeKind::Azure => azure::create_pull_request(&api, &pr).await,
    }
}

async fn ci_one(api: &Api, sha: &str) -> Result<CiStatus, AppError> {
    match api.repo.kind {
        ForgeKind::Github => github::ci_status(api, sha).await,
        ForgeKind::Gitlab => gitlab::ci_status(api, sha).await,
        ForgeKind::Bitbucket => bitbucket::ci_status(api, sha).await,
        ForgeKind::Azure => azure::ci_status(api, sha).await,
    }
}

/// CI status of several commits. A commit the service does not know (not
/// pushed) comes back as "none".
pub async fn ci_statuses(
    repo: &Path,
    shas: Vec<String>,
    creds: Option<Credentials>,
) -> Result<std::collections::HashMap<String, CiStatus>, AppError> {
    let api = api(repo, creds)?;
    let mut out = std::collections::HashMap::new();
    for sha in shas.into_iter().take(30) {
        let st = match ci_one(&api, &sha).await {
            Ok(st) => st,
            // Unknown commit (422 / 404): nothing ran on it.
            Err(AppError::Git(_)) => combine(Vec::new()),
            Err(e) => return Err(e),
        };
        out.insert(sha, st);
    }
    Ok(out)
}

pub async fn pull_request_detail(
    repo: &Path,
    number: u64,
    creds: Option<Credentials>,
) -> Result<PrDetail, AppError> {
    let api = api(repo, creds)?;
    let mut detail = match api.repo.kind {
        ForgeKind::Github => github::detail(&api, number).await?,
        ForgeKind::Gitlab => gitlab::detail(&api, number).await?,
        ForgeKind::Bitbucket => bitbucket::detail(&api, number).await?,
        ForgeKind::Azure => azure::detail(&api, number).await?,
    };
    if let Some(sha) = detail.pr.head_sha.clone() {
        detail.ci = ci_one(&api, &sha)
            .await
            .unwrap_or_else(|_| combine(Vec::new()));
    }
    Ok(detail)
}

pub async fn submit_review(
    repo: &Path,
    number: u64,
    event: ReviewEvent,
    body: String,
    creds: Option<Credentials>,
) -> Result<(), AppError> {
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::submit_review(&api, number, event, &body).await,
        ForgeKind::Gitlab => gitlab::submit_review(&api, number, event, &body).await,
        ForgeKind::Bitbucket => bitbucket::submit_review(&api, number, event, &body).await,
        ForgeKind::Azure => azure::submit_review(&api, number, event, &body).await,
    }
}

pub async fn add_comment(
    repo: &Path,
    number: u64,
    body: String,
    creds: Option<Credentials>,
) -> Result<(), AppError> {
    if body.trim().is_empty() {
        return Err(AppError::Other("Write a comment first".into()));
    }
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::add_comment(&api, number, &body).await,
        ForgeKind::Gitlab => gitlab::add_comment(&api, number, &body).await,
        ForgeKind::Bitbucket => bitbucket::add_comment(&api, number, &body).await,
        ForgeKind::Azure => azure::add_comment(&api, number, &body).await,
    }
}

pub async fn issues(repo: &Path, creds: Option<Credentials>) -> Result<Vec<Issue>, AppError> {
    let api = api(repo, creds)?;
    match api.repo.kind {
        ForgeKind::Github => github::issues(&api).await,
        ForgeKind::Gitlab => gitlab::issues(&api).await,
        ForgeKind::Bitbucket => bitbucket::issues(&api).await,
        // Work items are Boards' business: Settings → Integrations.
        ForgeKind::Azure => Ok(Vec::new()),
    }
}

/// The signed-in user's login on the service.
pub async fn viewer(repo: &Path, creds: Option<Credentials>) -> Result<String, AppError> {
    viewer_of(&api(repo, creds)?).await
}

async fn viewer_of(api: &Api) -> Result<String, AppError> {
    if api.repo.kind == ForgeKind::Azure {
        return Ok(azure::me(api).await?.1);
    }
    let v = api.get("/user").await?;
    let login = match api.repo.kind {
        ForgeKind::Github => s(&v["login"]),
        ForgeKind::Gitlab => s(&v["username"]),
        ForgeKind::Bitbucket => v["username"]
            .as_str()
            .or(v["nickname"].as_str())
            .unwrap_or("")
            .to_string(),
        ForgeKind::Azure => unreachable!(),
    };
    Ok(login)
}

// ─── SSH keys ───

/// Add a public key to the signed-in account on `host` (GitHub, GitLab or
/// Bitbucket Cloud). The token needs the right to manage keys: GitHub's
/// "admin:public_key" / "Git SSH keys", GitLab's "api", Bitbucket's
/// "account: write"; without it the call fails with "ssh-key-scope".
pub async fn add_ssh_key(
    host: &str,
    title: &str,
    key: &str,
    creds: Option<Credentials>,
) -> Result<(), AppError> {
    let repo = parse_remote(&format!("https://{host}/x/y.git"), "")
        .ok_or_else(|| AppError::Other("ssh-key-unknown-host".into()))?;
    add_ssh_key_with(&Api::new(repo, creds)?, title, key).await
}

async fn add_ssh_key_with(api: &Api, title: &str, key: &str) -> Result<(), AppError> {
    let key = key.trim();
    let sent = match api.repo.kind {
        ForgeKind::Github | ForgeKind::Gitlab => {
            api.post(
                "/user/keys",
                serde_json::json!({ "title": title, "key": key }),
            )
            .await
        }
        ForgeKind::Bitbucket => {
            let me = api.get("/user").await?;
            let uuid = s(&me["uuid"]).replace('{', "%7B").replace('}', "%7D");
            api.post(
                &format!("/users/{uuid}/ssh-keys"),
                serde_json::json!({ "key": key, "label": title }),
            )
            .await
        }
        // Azure DevOps has no public API for SSH keys.
        ForgeKind::Azure => return Err(AppError::Other("ssh-key-unknown-host".into())),
    };
    match sent {
        Ok(_) => Ok(()),
        Err(AppError::Git(msg)) => Err(match ssh_key_error(&msg) {
            Some(code) => AppError::Other(code.into()),
            None => AppError::Git(msg),
        }),
        Err(e) => Err(e),
    }
}

/// The key is already on an account, or the token may not add keys.
fn ssh_key_error(msg: &str) -> Option<&'static str> {
    if msg.to_lowercase().contains("already") {
        Some("ssh-key-in-use")
    } else if msg.ends_with("[403]") || msg.ends_with("[404]") {
        Some("ssh-key-scope")
    } else {
        None
    }
}

// ─── Checkout ───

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

/// Where to fetch a fork's pull request from: (remote or URL, source ref).
fn fork_source(
    fr: &ForgeRepo,
    number: u64,
    head_ref: &str,
    head_repo: Option<&str>,
) -> (String, String) {
    match fr.kind {
        ForgeKind::Github => (fr.remote.clone(), format!("refs/pull/{number}/head")),
        ForgeKind::Gitlab => (
            fr.remote.clone(),
            format!("refs/merge-requests/{number}/head"),
        ),
        // Azure DevOps: the fork's branch, from the fork's own URL.
        ForgeKind::Azure => (
            head_repo
                .map(str::to_string)
                .unwrap_or_else(|| fr.remote.clone()),
            format!("refs/heads/{head_ref}"),
        ),
        // Bitbucket has no pull request refs: fetch the fork's branch.
        ForgeKind::Bitbucket => (
            head_repo
                .map(|h| format!("https://{}/{h}.git", fr.host))
                .unwrap_or_else(|| fr.remote.clone()),
            format!("refs/heads/{head_ref}"),
        ),
    }
}

/// Check out a pull request: its own branch when it lives in this
/// repository, a `pr/<number>` branch when it comes from a fork. An existing
/// local branch is fast-forwarded when possible and left as is otherwise.
/// Returns the branch name.
pub fn checkout_pull_request(
    repo: &Path,
    pr: &PullRequest,
    opts: NetOptions,
) -> Result<String, AppError> {
    let fr = require(repo)?;
    checkout_with(repo, &fr, pr, opts)
}

fn checkout_with(
    repo: &Path,
    fr: &ForgeRepo,
    pr: &PullRequest,
    opts: NetOptions,
) -> Result<String, AppError> {
    let remote = fr.remote.as_str();
    let number = pr.number;
    let (branch, tracking, source, src_ref) = if pr.same_repo {
        (
            pr.head_ref.clone(),
            format!("{remote}/{}", pr.head_ref),
            remote.to_string(),
            format!("refs/heads/{}", pr.head_ref),
        )
    } else {
        let (source, src_ref) = fork_source(fr, number, &pr.head_ref, pr.head_repo.as_deref());
        (
            format!("pr/{number}"),
            format!("{remote}/pr/{number}"),
            source,
            src_ref,
        )
    };
    let refspec = format!("+{src_ref}:refs/remotes/{tracking}");
    let out = network::run(
        &["fetch", "--progress", &source, &refspec],
        Some(repo),
        opts,
    )?;
    if !out.success {
        return Err(network::classify_failure(&out.stderr, "Fetch failed"));
    }
    if local_branch_exists(repo, &branch) {
        run(repo, &["checkout", "--quiet", &branch, "--"])?;
        let _ = run(repo, &["merge", "--ff-only", "--quiet", &tracking]);
    } else if pr.same_repo {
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
pub(crate) mod mock;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn splits_remote_urls() {
        let gh = Some(("github.com".to_string(), "me/repo".to_string()));
        assert_eq!(split_remote_url("https://github.com/me/repo.git"), gh);
        assert_eq!(split_remote_url("https://user@github.com/me/repo/"), gh);
        assert_eq!(split_remote_url("git@github.com:me/repo.git"), gh);
        assert_eq!(split_remote_url("ssh://git@github.com:22/me/repo.git"), gh);
        assert_eq!(
            split_remote_url("https://gitlab.example.com/a/b/c.git"),
            Some(("gitlab.example.com".into(), "a/b/c".into()))
        );
        assert_eq!(split_remote_url("/local/path"), None);
        assert_eq!(split_remote_url("https://github.com/me"), None);
    }

    #[test]
    fn recognizes_azure_devops_remotes() {
        for (url, web) in [
            (
                "https://dev.azure.com/acme/Big%20Web/_git/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
            (
                "https://ana@dev.azure.com/acme/Big%20Web/_git/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
            (
                "git@ssh.dev.azure.com:v3/acme/Big%20Web/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
            (
                "https://acme.visualstudio.com/Big%20Web/_git/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
            (
                "https://acme.visualstudio.com/DefaultCollection/Big%20Web/_git/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
            (
                "acme@vs-ssh.visualstudio.com:v3/acme/Big%20Web/app",
                "https://dev.azure.com/acme/Big%20Web/_git/app",
            ),
        ] {
            let r = parse_remote(url, "origin").unwrap_or_else(|| panic!("{url}"));
            assert_eq!(r.kind, ForgeKind::Azure, "{url}");
            assert_eq!(r.host, "dev.azure.com");
            assert_eq!(
                (r.owner.as_str(), r.name.as_str()),
                ("acme/Big Web", "app"),
                "{url}"
            );
            assert_eq!(r.web_url, web);
            assert_eq!(r.api, "https://dev.azure.com/acme");
        }
        assert!(parse_remote("https://dev.azure.com/acme/app.git", "origin").is_none());
        assert_eq!(
            credential_target(&parse_remote("https://dev.azure.com/acme/p/_git/r", "o").unwrap()),
            "protocol=https\nhost=dev.azure.com\npath=acme\n"
        );
        let pat = Credentials {
            username: "ana".into(),
            password: "pat".into(),
            remember: false,
        };
        assert_eq!(
            auth_for(ForgeKind::Azure, &pat),
            Auth::Basic("ana".into(), "pat".into())
        );
        let jwt = Credentials {
            username: "".into(),
            password: "eyJhbGc".into(),
            remember: false,
        };
        assert_eq!(
            auth_for(ForgeKind::Azure, &jwt),
            Auth::Bearer("eyJhbGc".into())
        );
    }

    #[test]
    fn recognizes_services() {
        let r = parse_remote("git@github.com:me/repo.git", "origin").unwrap();
        assert_eq!(
            (r.kind, r.owner.as_str(), r.name.as_str()),
            (ForgeKind::Github, "me", "repo")
        );
        assert_eq!(r.api, "https://api.github.com");
        assert_eq!(r.web_url, "https://github.com/me/repo");

        let r = parse_remote("https://gitlab.com/group/sub/proj.git", "origin").unwrap();
        assert_eq!(
            (r.kind, r.owner.as_str(), r.name.as_str()),
            (ForgeKind::Gitlab, "group/sub", "proj")
        );
        assert_eq!(r.api, "https://gitlab.com/api/v4");

        let r = parse_remote("git@gitlab.acme.io:team/app.git", "lab").unwrap();
        assert_eq!(r.kind, ForgeKind::Gitlab);
        assert_eq!(r.api, "https://gitlab.acme.io/api/v4");

        let r = parse_remote("https://ana@bitbucket.org/ws/app.git", "bb").unwrap();
        assert_eq!((r.kind, r.owner.as_str()), (ForgeKind::Bitbucket, "ws"));

        assert!(parse_remote("https://notgithub.com/me/repo", "o").is_none());
        assert!(parse_remote("https://github.com/me/repo/tree/x", "o").is_none());
        assert!(parse_remote("https://example.com/me/repo", "o").is_none());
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
            &["remote", "add", "origin", "https://gitlab.com/org/repo"],
        );
        let f = detect(r).unwrap();
        assert_eq!((f.remote.as_str(), f.kind), ("origin", ForgeKind::Gitlab));
    }

    #[test]
    fn combines_check_states() {
        let c = |state: &str| Check {
            name: state.into(),
            state: state.into(),
            url: None,
            description: String::new(),
        };
        assert_eq!(combine(vec![]).state, "none");
        assert_eq!(combine(vec![c("success"), c("pending")]).state, "pending");
        assert_eq!(combine(vec![c("pending"), c("failure")]).state, "failure");
        assert_eq!(combine(vec![c("success"), c("neutral")]).state, "success");
        assert_eq!(combine(vec![c("neutral")]).state, "neutral");
    }

    #[test]
    fn auth_per_service() {
        let creds = |u: &str| Credentials {
            username: u.into(),
            password: "secret".into(),
            remember: false,
        };
        assert_eq!(
            auth_for(ForgeKind::Github, &creds("ana")),
            Auth::Bearer("secret".into())
        );
        assert_eq!(
            auth_for(ForgeKind::Bitbucket, &creds("ana")),
            Auth::Basic("ana".into(), "secret".into())
        );
        assert_eq!(
            auth_for(ForgeKind::Bitbucket, &creds("x-token-auth")),
            Auth::Bearer("secret".into())
        );
    }

    #[test]
    fn error_messages() {
        let v = serde_json::json!({"message": "Validation Failed", "errors": [{"message": "A pull request already exists"}]});
        assert_eq!(
            api_message(&v, 422),
            "Validation Failed (A pull request already exists) [422]"
        );
        let v = serde_json::json!({"error": {"message": "Repository not found"}});
        assert_eq!(api_message(&v, 404), "Repository not found [404]");
        let v = serde_json::json!({"message": {"source_branch": ["is invalid"]}});
        assert_eq!(api_message(&v, 400), "source_branch is invalid [400]");
    }

    fn pr(number: u64, head_ref: &str, same_repo: bool, head_repo: Option<&str>) -> PullRequest {
        PullRequest {
            number,
            title: String::new(),
            html_url: String::new(),
            draft: false,
            author: String::new(),
            head_ref: head_ref.into(),
            head_sha: None,
            head_repo: head_repo.map(str::to_string),
            same_repo,
            base_ref: "main".into(),
            updated_at: String::new(),
            reviewers: vec![],
        }
    }

    #[tokio::test]
    async fn knows_the_signed_in_user_and_requested_reviewers() {
        let m = mock::serve(vec![(
            "GET",
            "/user",
            200,
            serde_json::json!({"login": "ana", "username": "ana-gl", "nickname": "ana-bb"}),
        )]);
        assert_eq!(
            viewer_of(&m.api(ForgeKind::Github, "o", "r"))
                .await
                .unwrap(),
            "ana"
        );
        assert_eq!(
            viewer_of(&m.api(ForgeKind::Gitlab, "o", "r"))
                .await
                .unwrap(),
            "ana-gl"
        );
        assert_eq!(
            viewer_of(&m.api(ForgeKind::Bitbucket, "o", "r"))
                .await
                .unwrap(),
            "ana-gl"
        );
        let gh = github::to_pull_request(
            &serde_json::json!({"requested_reviewers": [{"login": "bo"}, {"login": "cy"}]}),
            "o/r",
        );
        assert_eq!(gh.reviewers, vec!["bo", "cy"]);
        let gl = gitlab::to_pull_request(&serde_json::json!({"reviewers": [{"username": "bo"}]}));
        assert_eq!(gl.reviewers, vec!["bo"]);
    }

    #[tokio::test]
    async fn adds_ssh_keys_to_the_account() {
        let m = mock::serve(vec![
            ("POST", "/user/keys", 201, serde_json::json!({"id": 1})),
            ("GET", "/user", 200, serde_json::json!({"uuid": "{u-1}"})),
            (
                "POST",
                "/users/%7Bu-1%7D/ssh-keys",
                201,
                serde_json::json!({}),
            ),
        ]);
        add_ssh_key_with(
            &m.api(ForgeKind::Github, "x", "y"),
            "Laptop",
            "ssh-ed25519 AAA a@b\n",
        )
        .await
        .unwrap();
        add_ssh_key_with(
            &m.api(ForgeKind::Gitlab, "x", "y"),
            "Laptop",
            "ssh-ed25519 AAA",
        )
        .await
        .unwrap();
        add_ssh_key_with(
            &m.api(ForgeKind::Bitbucket, "x", "y"),
            "Laptop",
            "ssh-ed25519 AAA",
        )
        .await
        .unwrap();
        let seen = m.seen.lock().unwrap().clone();
        assert_eq!(
            seen[0].body,
            serde_json::json!({"title": "Laptop", "key": "ssh-ed25519 AAA a@b"})
        );
        assert_eq!(seen[3].url, "/users/%7Bu-1%7D/ssh-keys");
        assert_eq!(
            seen[3].body,
            serde_json::json!({"key": "ssh-ed25519 AAA", "label": "Laptop"})
        );

        let taken = mock::serve(vec![(
            "POST",
            "/user/keys",
            422,
            serde_json::json!({"message": "Validation Failed", "errors": [{"message": "key is already in use"}]}),
        )]);
        let err = add_ssh_key_with(&taken.api(ForgeKind::Github, "x", "y"), "t", "k")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "ssh-key-in-use");
        let gl_taken = mock::serve(vec![(
            "POST",
            "/user/keys",
            400,
            serde_json::json!({"message": {"fingerprint": ["has already been taken"]}}),
        )]);
        let err = add_ssh_key_with(&gl_taken.api(ForgeKind::Gitlab, "x", "y"), "t", "k")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "ssh-key-in-use");
        // No route: 404, what GitHub answers a token without the scope.
        let scope = mock::serve(vec![]);
        let err = add_ssh_key_with(&scope.api(ForgeKind::Github, "x", "y"), "t", "k")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "ssh-key-scope");
        assert_eq!(
            add_ssh_key("example.com", "t", "k", None)
                .await
                .unwrap_err()
                .to_string(),
            "ssh-key-unknown-host"
        );
    }

    #[test]
    fn checks_out_fork_and_same_repo_pull_requests() {
        let root = tempfile::tempdir().unwrap();
        let seed = new_repo();
        commit_file(seed.path(), "a.txt", "1\n", "first");
        git_run(seed.path(), &["checkout", "-q", "-b", "feature"]);
        commit_file(seed.path(), "f.txt", "f\n", "feature");
        let head = git_run(seed.path(), &["rev-parse", "HEAD"]);
        // GitHub / GitLab expose a PR's head under these refs.
        git_run(seed.path(), &["update-ref", "refs/pull/7/head", &head]);
        git_run(
            seed.path(),
            &["update-ref", "refs/merge-requests/8/head", &head],
        );
        git_run(seed.path(), &["checkout", "-q", "main"]);

        let work = root.path().join("work");
        network::clone(&seed.path().to_string_lossy(), &work, NetOptions::default()).unwrap();
        let mut fr = parse_remote("https://github.com/o/r.git", "origin").unwrap();

        let b = checkout_with(
            &work,
            &fr,
            &pr(7, "feature", false, Some("x/r")),
            NetOptions::default(),
        )
        .unwrap();
        assert_eq!(b, "pr/7");
        assert_eq!(git_run(&work, &["rev-parse", "HEAD"]), head);

        fr.kind = ForgeKind::Gitlab;
        let b = checkout_with(
            &work,
            &fr,
            &pr(8, "feature", false, None),
            NetOptions::default(),
        )
        .unwrap();
        assert_eq!(b, "pr/8");

        let b = checkout_with(
            &work,
            &fr,
            &pr(7, "feature", true, None),
            NetOptions::default(),
        )
        .unwrap();
        assert_eq!(b, "feature");
        assert_eq!(
            git_run(&work, &["rev-parse", "--abbrev-ref", "feature@{u}"]),
            "origin/feature"
        );
        git_run(&work, &["checkout", "-q", "main"]);
        checkout_with(
            &work,
            &fr,
            &pr(7, "feature", true, None),
            NetOptions::default(),
        )
        .unwrap();
        assert_eq!(git_run(&work, &["branch", "--show-current"]), "feature");

        // Bitbucket forks are fetched from the fork's own URL.
        fr.kind = ForgeKind::Bitbucket;
        let (src, r) = fork_source(&fr, 3, "fix", Some("other/r"));
        assert_eq!(
            (src.as_str(), r.as_str()),
            ("https://github.com/other/r.git", "refs/heads/fix")
        );
    }

    /// Reaches the real API without credentials (run with --ignored).
    #[tokio::test]
    #[ignore]
    async fn tls_client_reaches_the_api() {
        let resp = client()
            .unwrap()
            .get("https://api.github.com/zen")
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success() || resp.status() == reqwest::StatusCode::FORBIDDEN);
    }
}
