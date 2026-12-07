//! Issue trackers outside the git hosting service: Jira Cloud, Linear and
//! Azure DevOps Boards. One operation that matters for a developer's day —
//! the open work assigned to me — plus connecting and disconnecting.
//!
//! Tokens go to the user's git credential store (the system keychain), under
//! a host and user name of their own so they never mix with the tokens git
//! uses to push. Which accounts are connected (no secrets) is kept by the
//! frontend.

use crate::error::AppError;
use crate::git::forge::{api_message, client};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackerKind {
    Jira,
    Linear,
    Azure,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TrackerAccount {
    pub kind: TrackerKind,
    /// Jira: the site ("acme.atlassian.net"); Azure DevOps: the
    /// organization; Linear: empty.
    pub site: String,
    /// Jira: the account email (with the API token). Empty otherwise.
    pub username: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TrackerIssue {
    pub kind: TrackerKind,
    /// "PROJ-12", "ENG-4", or the work item number.
    pub key: String,
    pub title: String,
    pub url: String,
    pub status: String,
    /// Project (Jira, Azure DevOps) or team (Linear).
    pub project: String,
    /// "Bug", "Task", "User Story"… (empty for Linear).
    pub issue_type: String,
    pub updated_at: String,
    /// The branch name the tracker suggests (Linear does).
    pub branch_name: Option<String>,
}

fn label(kind: TrackerKind) -> &'static str {
    match kind {
        TrackerKind::Jira => "Jira",
        TrackerKind::Linear => "Linear",
        TrackerKind::Azure => "Azure DevOps",
    }
}

fn valid_site(account: &TrackerAccount) -> bool {
    let s = account.site.trim();
    match account.kind {
        TrackerKind::Linear => true,
        TrackerKind::Jira => {
            !s.is_empty()
                && s.contains('.')
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
        }
        TrackerKind::Azure => {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        }
    }
}

/// Accept "https://acme.atlassian.net/jira/…" or "dev.azure.com/acme" too.
pub fn normalize(mut account: TrackerAccount) -> TrackerAccount {
    let s = account.site.trim();
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    account.site = match account.kind {
        TrackerKind::Jira => s.split('/').next().unwrap_or("").to_lowercase(),
        TrackerKind::Azure => {
            let s = s.strip_prefix("dev.azure.com/").unwrap_or(s);
            // "acme.visualstudio.com" is the old address of organization acme.
            let s = s.split('/').next().unwrap_or("");
            s.strip_suffix(".visualstudio.com").unwrap_or(s).to_string()
        }
        TrackerKind::Linear => String::new(),
    };
    account.username = account.username.trim().to_string();
    account
}

// ─── Stored tokens ───

/// Where the token is kept: a host, and a user name that is not one git
/// would use for that host.
fn credential_key(account: &TrackerAccount) -> (String, String) {
    match account.kind {
        TrackerKind::Jira => (account.site.clone(), account.username.clone()),
        TrackerKind::Linear => ("api.linear.app".into(), "gitferrum-linear".into()),
        TrackerKind::Azure => (
            "dev.azure.com".into(),
            format!("gitferrum-boards-{}", account.site),
        ),
    }
}

fn credential_input(account: &TrackerAccount, token: Option<&str>) -> String {
    let (host, user) = credential_key(account);
    let mut s = format!("protocol=https\nhost={host}\nusername={user}\n");
    if let Some(t) = token {
        s.push_str(&format!("password={t}\n"));
    }
    s.push('\n');
    s
}

/// e2e tests keep tokens in memory, away from the real keychain.
#[cfg(feature = "e2e")]
static TEST_STORE: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

fn store_token(account: &TrackerAccount, token: &str) {
    #[cfg(feature = "e2e")]
    {
        let key = credential_input(account, None);
        let mut store = TEST_STORE.lock().unwrap();
        store.retain(|(k, _)| *k != key);
        store.push((key, token.to_string()));
    }
    #[cfg(not(feature = "e2e"))]
    let _ = crate::git::forge::credential("approve", &credential_input(account, Some(token)));
}

fn stored_token(account: &TrackerAccount) -> Option<String> {
    #[cfg(feature = "e2e")]
    {
        let key = credential_input(account, None);
        TEST_STORE
            .lock()
            .unwrap()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, t)| t.clone())
    }
    #[cfg(not(feature = "e2e"))]
    {
        let out = crate::git::forge::credential("fill", &credential_input(account, None))?;
        let token = out.lines().find_map(|l| l.strip_prefix("password="))?;
        (!token.is_empty()).then(|| token.to_string())
    }
}

fn forget_token(account: &TrackerAccount) {
    #[cfg(feature = "e2e")]
    {
        let key = credential_input(account, None);
        TEST_STORE.lock().unwrap().retain(|(k, _)| *k != key);
    }
    #[cfg(not(feature = "e2e"))]
    if let Some(token) = stored_token(account) {
        let _ = crate::git::forge::credential("reject", &credential_input(account, Some(&token)));
    }
}

// ─── HTTP ───

#[cfg(feature = "e2e")]
fn api_override() -> Option<String> {
    std::env::var("GITFERRUM_TRACKER_API").ok()
}
#[cfg(not(feature = "e2e"))]
fn api_override() -> Option<String> {
    None
}

struct Session {
    account: TrackerAccount,
    token: String,
    /// Jira: the site; Linear: the GraphQL endpoint; Azure: the organization.
    base: String,
}

impl Session {
    fn new(account: TrackerAccount, token: String, root: Option<String>) -> Self {
        let base = match account.kind {
            TrackerKind::Jira => root.unwrap_or_else(|| format!("https://{}", account.site)),
            TrackerKind::Linear => root.map_or("https://api.linear.app/graphql".into(), |r| {
                format!("{r}/graphql")
            }),
            TrackerKind::Azure => format!(
                "{}/{}",
                root.unwrap_or_else(|| "https://dev.azure.com".into()),
                account.site
            ),
        };
        Session {
            account,
            token,
            base,
        }
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, AppError> {
        let req = match self.account.kind {
            TrackerKind::Jira => req.basic_auth(&self.account.username, Some(&self.token)),
            // A personal API key goes as it is, without "Bearer".
            TrackerKind::Linear => req.header("Authorization", &self.token),
            TrackerKind::Azure => req.basic_auth("", Some(&self.token)),
        };
        let resp = req
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| AppError::Network {
                code: "offline",
                detail: e.to_string(),
            })?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        // Azure DevOps answers a bad token with a sign-in page (203 / 302).
        let html = text.trim_start().starts_with('<');
        if status == reqwest::StatusCode::UNAUTHORIZED
            || status == reqwest::StatusCode::FORBIDDEN
            || (status.is_success() && html)
        {
            return Err(AppError::Other("tracker-auth".into()));
        }
        if !status.is_success() {
            let msg = value["errorMessages"][0]
                .as_str()
                .map(|m| format!("{m} [{}]", status.as_u16()))
                .unwrap_or_else(|| api_message(&value, status.as_u16()));
            return Err(AppError::Git(format!(
                "{}: {msg}",
                label(self.account.kind)
            )));
        }
        if let Some(err) = value["errors"].as_array().and_then(|e| e.first()) {
            // GraphQL reports failures in a 200.
            if err["extensions"]["code"] == "AUTHENTICATION_ERROR" {
                return Err(AppError::Other("tracker-auth".into()));
            }
            return Err(AppError::Git(format!(
                "{}: {}",
                label(self.account.kind),
                err["message"].as_str().unwrap_or("request failed")
            )));
        }
        Ok(value)
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> Result<reqwest::Url, AppError> {
        reqwest::Url::parse_with_params(&format!("{}{path}", self.base), query)
            .map_err(|e| AppError::Other(e.to_string()))
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, AppError> {
        let req = client()?.get(self.url(path, query)?);
        self.send(req).await
    }

    async fn post(
        &self,
        path: &str,
        query: &[(&str, &str)],
        body: Value,
    ) -> Result<Value, AppError> {
        let req = client()?.post(self.url(path, query)?).json(&body);
        self.send(req).await
    }

    async fn graphql(&self, query: &str) -> Result<Value, AppError> {
        self.post("", &[], json!({ "query": query })).await
    }

    /// The signed-in user's name, which also proves the token works.
    async fn me(&self) -> Result<String, AppError> {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        Ok(match self.account.kind {
            TrackerKind::Jira => s(&self.get("/rest/api/3/myself", &[]).await?["displayName"]),
            TrackerKind::Linear => {
                s(&self.graphql("{ viewer { name } }").await?["data"]["viewer"]["name"])
            }
            TrackerKind::Azure => {
                let v = self.get("/_apis/connectionData", &[]).await?;
                let user = &v["authenticatedUser"];
                // An anonymous answer means the token was not taken.
                if user["descriptor"]
                    .as_str()
                    .unwrap_or("")
                    .contains("Anonymous")
                    || user.is_null()
                {
                    return Err(AppError::Other("tracker-auth".into()));
                }
                s(&user["providerDisplayName"])
            }
        })
    }

    async fn issues(&self) -> Result<Vec<TrackerIssue>, AppError> {
        match self.account.kind {
            TrackerKind::Jira => {
                let v = self
                    .get(
                        "/rest/api/3/search/jql",
                        &[
                            (
                                "jql",
                                "assignee = currentUser() AND statusCategory != Done ORDER BY updated DESC",
                            ),
                            ("fields", "summary,status,issuetype,project,updated"),
                            ("maxResults", "50"),
                        ],
                    )
                    .await?;
                Ok(jira_issues(&v, &self.account.site))
            }
            TrackerKind::Linear => {
                let v = self.graphql(LINEAR_ISSUES).await?;
                Ok(linear_issues(&v))
            }
            TrackerKind::Azure => {
                let found = self
                    .post(
                        "/_apis/wit/wiql",
                        &[("api-version", "7.1"), ("$top", "50")],
                        json!({ "query": AZURE_WIQL }),
                    )
                    .await?;
                let ids: Vec<String> = found["workItems"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|w| w["id"].as_u64())
                            .map(|i| i.to_string())
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.is_empty() {
                    return Ok(vec![]);
                }
                let items = self
                    .get(
                        "/_apis/wit/workitems",
                        &[
                            ("ids", &ids.join(",")),
                            (
                                "fields",
                                "System.Title,System.State,System.WorkItemType,System.TeamProject,System.ChangedDate",
                            ),
                            ("api-version", "7.1"),
                        ],
                    )
                    .await?;
                Ok(azure_issues(&items, &self.account.site))
            }
        }
    }
}

const LINEAR_ISSUES: &str = r#"{ viewer { assignedIssues(first: 50, orderBy: updatedAt, filter: { state: { type: { nin: ["completed", "canceled"] } } }) { nodes { identifier title url updatedAt branchName state { name } team { key name } } } } }"#;

const AZURE_WIQL: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.AssignedTo] = @Me AND [System.State] NOT IN ('Closed', 'Done', 'Removed', 'Resolved', 'Completed') ORDER BY [System.ChangedDate] DESC";

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn jira_issues(v: &Value, site: &str) -> Vec<TrackerIssue> {
    v["issues"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| {
                    let f = &i["fields"];
                    let key = text(&i["key"]);
                    TrackerIssue {
                        kind: TrackerKind::Jira,
                        url: format!("https://{site}/browse/{key}"),
                        key,
                        title: text(&f["summary"]),
                        status: text(&f["status"]["name"]),
                        project: text(&f["project"]["name"]),
                        issue_type: text(&f["issuetype"]["name"]),
                        updated_at: text(&f["updated"]),
                        branch_name: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn linear_issues(v: &Value) -> Vec<TrackerIssue> {
    v["data"]["viewer"]["assignedIssues"]["nodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| TrackerIssue {
                    kind: TrackerKind::Linear,
                    key: text(&i["identifier"]),
                    title: text(&i["title"]),
                    url: text(&i["url"]),
                    status: text(&i["state"]["name"]),
                    project: text(&i["team"]["name"]),
                    issue_type: String::new(),
                    updated_at: text(&i["updatedAt"]),
                    branch_name: i["branchName"]
                        .as_str()
                        .filter(|b| !b.is_empty())
                        .map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn azure_issues(v: &Value, org: &str) -> Vec<TrackerIssue> {
    v["value"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| {
                    let f = &i["fields"];
                    let id = i["id"].as_u64().unwrap_or(0).to_string();
                    let project = text(&f["System.TeamProject"]);
                    TrackerIssue {
                        kind: TrackerKind::Azure,
                        url: format!(
                            "https://dev.azure.com/{org}/{}/_workitems/edit/{id}",
                            project.replace(' ', "%20")
                        ),
                        key: id,
                        title: text(&f["System.Title"]),
                        status: text(&f["System.State"]),
                        project,
                        issue_type: text(&f["System.WorkItemType"]),
                        updated_at: text(&f["System.ChangedDate"]),
                        branch_name: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

// ─── Operations ───

fn checked(account: TrackerAccount) -> Result<TrackerAccount, AppError> {
    let account = normalize(account);
    if !valid_site(&account) {
        return Err(AppError::Other("tracker-bad-site".into()));
    }
    if account.kind == TrackerKind::Jira && !account.username.contains('@') {
        return Err(AppError::Other("tracker-bad-email".into()));
    }
    Ok(account)
}

/// Check the token against the service, then keep it. Returns the account
/// as stored (site normalized) and the user's name on the service.
pub async fn connect(
    account: TrackerAccount,
    token: String,
) -> Result<(TrackerAccount, String), AppError> {
    let account = checked(account)?;
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(AppError::Other("tracker-auth".into()));
    }
    let session = Session::new(account.clone(), token.clone(), api_override());
    let name = session.me().await?;
    store_token(&account, &token);
    Ok((account, name))
}

pub fn disconnect(account: TrackerAccount) {
    forget_token(&normalize(account));
}

/// Open issues / work items assigned to the signed-in user, recent first.
pub async fn issues(account: TrackerAccount) -> Result<Vec<TrackerIssue>, AppError> {
    let account = checked(account)?;
    let token =
        stored_token(&account).ok_or_else(|| AppError::Other("tracker-not-connected".into()))?;
    Session::new(account, token, api_override()).issues().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::forge::mock;

    fn account(kind: TrackerKind, site: &str, user: &str) -> TrackerAccount {
        TrackerAccount {
            kind,
            site: site.into(),
            username: user.into(),
        }
    }

    #[test]
    fn normalizes_sites_and_keeps_tokens_apart() {
        let j = normalize(account(
            TrackerKind::Jira,
            "https://Acme.atlassian.net/jira/software",
            " ana@acme.io ",
        ));
        assert_eq!(
            (j.site.as_str(), j.username.as_str()),
            ("acme.atlassian.net", "ana@acme.io")
        );
        assert_eq!(
            normalize(account(
                TrackerKind::Azure,
                "https://dev.azure.com/acme/Web",
                ""
            ))
            .site,
            "acme"
        );
        assert_eq!(
            normalize(account(TrackerKind::Azure, "acme.visualstudio.com", "")).site,
            "acme"
        );
        assert!(checked(account(TrackerKind::Jira, "acme", "ana@acme.io")).is_err());
        assert_eq!(
            checked(account(TrackerKind::Jira, "acme.atlassian.net", "ana"))
                .unwrap_err()
                .to_string(),
            "tracker-bad-email"
        );
        assert_eq!(
            checked(account(TrackerKind::Azure, "a b", ""))
                .unwrap_err()
                .to_string(),
            "tracker-bad-site"
        );
        assert_eq!(
            credential_key(&account(TrackerKind::Azure, "acme", "")),
            ("dev.azure.com".into(), "gitferrum-boards-acme".into())
        );
        assert_eq!(
            credential_input(&account(TrackerKind::Linear, "", ""), Some("k")),
            "protocol=https\nhost=api.linear.app\nusername=gitferrum-linear\npassword=k\n\n"
        );
    }

    #[tokio::test]
    async fn lists_jira_issues() {
        let m = mock::serve(vec![
            (
                "GET",
                "/rest/api/3/myself",
                200,
                json!({"displayName": "Ana"}),
            ),
            (
                "GET",
                "/rest/api/3/search/jql",
                200,
                json!({"issues": [{"key": "WEB-7", "fields": {
                    "summary": "Login fails", "status": {"name": "In Progress"},
                    "issuetype": {"name": "Bug"}, "project": {"name": "Web"},
                    "updated": "2026-01-02T10:00:00.000+0000"}}]}),
            ),
        ]);
        let s = Session::new(
            account(TrackerKind::Jira, "acme.atlassian.net", "ana@acme.io"),
            "tok".into(),
            Some(m.url.clone()),
        );
        assert_eq!(s.me().await.unwrap(), "Ana");
        let issues = s.issues().await.unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].key, "WEB-7");
        assert_eq!(issues[0].url, "https://acme.atlassian.net/browse/WEB-7");
        assert_eq!(issues[0].status, "In Progress");
        assert_eq!(issues[0].issue_type, "Bug");
        let seen = m.seen.lock().unwrap().clone();
        // Basic ana@acme.io:tok
        assert_eq!(seen[0].auth, "Basic YW5hQGFjbWUuaW86dG9r");
        assert!(seen[1].url.contains("jql=assignee+%3D+currentUser%28%29"));
    }

    #[tokio::test]
    async fn lists_linear_issues() {
        let m = mock::serve(vec![(
            "POST",
            "/graphql",
            200,
            json!({"data": {"viewer": {"name": "Ana", "assignedIssues": {"nodes": [{
                "identifier": "ENG-4", "title": "Faster sync", "url": "https://linear.app/acme/issue/ENG-4",
                "updatedAt": "2026-01-02T00:00:00Z", "branchName": "ana/eng-4-faster-sync",
                "state": {"name": "Todo"}, "team": {"key": "ENG", "name": "Engineering"}}]}}}}),
        )]);
        let s = Session::new(
            account(TrackerKind::Linear, "", ""),
            "lin_key".into(),
            Some(m.url.clone()),
        );
        assert_eq!(s.me().await.unwrap(), "Ana");
        let issues = s.issues().await.unwrap();
        assert_eq!(issues[0].key, "ENG-4");
        assert_eq!(
            issues[0].branch_name.as_deref(),
            Some("ana/eng-4-faster-sync")
        );
        assert_eq!(issues[0].project, "Engineering");
        assert_eq!(m.seen.lock().unwrap()[0].auth, "lin_key");

        let denied = mock::serve(vec![(
            "POST",
            "/graphql",
            200,
            json!({"errors": [{"message": "Authentication required", "extensions": {"code": "AUTHENTICATION_ERROR"}}]}),
        )]);
        let s = Session::new(
            account(TrackerKind::Linear, "", ""),
            "bad".into(),
            Some(denied.url.clone()),
        );
        assert_eq!(s.me().await.unwrap_err().to_string(), "tracker-auth");
    }

    #[tokio::test]
    async fn lists_azure_work_items() {
        let m = mock::serve(vec![
            (
                "GET",
                "/acme/_apis/connectionData",
                200,
                json!({"authenticatedUser": {"descriptor": "Microsoft.IdentityModel.Claims.ClaimsIdentity;x", "providerDisplayName": "Ana"}}),
            ),
            (
                "POST",
                "/acme/_apis/wit/wiql",
                200,
                json!({"workItems": [{"id": 12}, {"id": 30}]}),
            ),
            (
                "GET",
                "/acme/_apis/wit/workitems",
                200,
                json!({"value": [{"id": 12, "fields": {"System.Title": "Export CSV", "System.State": "Active",
                    "System.WorkItemType": "User Story", "System.TeamProject": "Big Web",
                    "System.ChangedDate": "2026-01-02T00:00:00Z"}}]}),
            ),
        ]);
        let s = Session::new(
            account(TrackerKind::Azure, "acme", ""),
            "pat".into(),
            Some(m.url.clone()),
        );
        assert_eq!(s.me().await.unwrap(), "Ana");
        let issues = s.issues().await.unwrap();
        assert_eq!(issues[0].key, "12");
        assert_eq!(issues[0].issue_type, "User Story");
        assert_eq!(
            issues[0].url,
            "https://dev.azure.com/acme/Big%20Web/_workitems/edit/12"
        );
        let seen = m.seen.lock().unwrap().clone();
        assert_eq!(seen[0].auth, "Basic OnBhdA==");
        assert!(seen[1].body["query"].as_str().unwrap().contains("@Me"));
        assert!(seen[2].url.contains("ids=12%2C30"));

        // A bad token may get a success status without a user.
        let anon = mock::serve(vec![("GET", "/acme/_apis/connectionData", 203, json!("x"))]);
        let s = Session::new(
            account(TrackerKind::Azure, "acme", ""),
            "bad".into(),
            Some(anon.url.clone()),
        );
        assert_eq!(s.me().await.unwrap_err().to_string(), "tracker-auth");

        let denied = mock::serve(vec![("GET", "/acme/_apis/connectionData", 401, json!({}))]);
        let s = Session::new(
            account(TrackerKind::Azure, "acme", ""),
            "bad".into(),
            Some(denied.url.clone()),
        );
        assert_eq!(s.me().await.unwrap_err().to_string(), "tracker-auth");
    }
}
