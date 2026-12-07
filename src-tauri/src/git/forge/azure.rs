//! Azure DevOps Services (dev.azure.com) Git REST API, version 7.1.
//!
//! A repository lives in an organization and a project: `ForgeRepo.owner`
//! is "organization/project" and the API root is the organization's.
//! People are named by their display name, on pull requests and for the
//! signed-in user alike, so "waiting on me" can be told.

use super::{
    combine, s, Api, Check, CiStatus, Comment, NewPullRequest, PrDetail, PrFile, PullRequest,
    Review, ReviewEvent,
};
use crate::error::AppError;
use serde_json::{json, Value};

const V: &str = "api-version=7.1";

/// Path segments as Azure DevOps wants them (projects may have spaces).
fn enc(segment: &str) -> String {
    segment
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn project(api: &Api) -> &str {
    api.repo
        .owner
        .split_once('/')
        .map_or("", |(_, project)| project)
}

fn base(api: &Api) -> String {
    format!(
        "/{}/_apis/git/repositories/{}",
        enc(project(api)),
        enc(&api.repo.name)
    )
}

fn branch(r: &Value) -> String {
    let r = r.as_str().unwrap_or("");
    r.strip_prefix("refs/heads/").unwrap_or(r).to_string()
}

pub fn to_pull_request(v: &Value, web_url: &str) -> PullRequest {
    let number = v["pullRequestId"].as_u64().unwrap_or(0);
    let head_repo = v["forkSource"]["repository"]["remoteUrl"]
        .as_str()
        .map(str::to_string);
    PullRequest {
        number,
        title: s(&v["title"]),
        html_url: format!("{web_url}/pullrequest/{number}"),
        draft: v["isDraft"].as_bool().unwrap_or(false),
        author: s(&v["createdBy"]["displayName"]),
        head_ref: branch(&v["sourceRefName"]),
        head_sha: v["lastMergeSourceCommit"]["commitId"]
            .as_str()
            .map(str::to_string),
        same_repo: head_repo.is_none(),
        head_repo,
        base_ref: branch(&v["targetRefName"]),
        updated_at: s(&v["creationDate"]),
        // People (not teams) who have not voted yet.
        reviewers: v["reviewers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| !r["isContainer"].as_bool().unwrap_or(false))
            .filter(|r| r["vote"].as_i64().unwrap_or(0) == 0)
            .map(|r| s(&r["displayName"]))
            .collect(),
    }
}

pub async fn pull_requests(api: &Api) -> Result<Vec<PullRequest>, AppError> {
    let v = api
        .get(&format!(
            "{}/pullrequests?searchCriteria.status=active&$top=50&{V}",
            base(api)
        ))
        .await?;
    Ok(v["value"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| to_pull_request(p, &api.repo.web_url))
                .collect()
        })
        .unwrap_or_default())
}

pub async fn default_branch(api: &Api) -> Result<String, AppError> {
    let v = api.get(&format!("{}?{V}", base(api))).await?;
    let b = branch(&v["defaultBranch"]);
    Ok(if b.is_empty() { "main".into() } else { b })
}

pub async fn create_pull_request(api: &Api, pr: &NewPullRequest) -> Result<PullRequest, AppError> {
    let body = json!({
        "sourceRefName": format!("refs/heads/{}", pr.head),
        "targetRefName": format!("refs/heads/{}", pr.base),
        "title": pr.title,
        "description": pr.body,
        "isDraft": pr.draft,
    });
    let v = api
        .post(&format!("{}/pullrequests?{V}", base(api)), body)
        .await?;
    Ok(to_pull_request(&v, &api.repo.web_url))
}

pub fn checks_from(statuses: &Value) -> Vec<Check> {
    statuses["value"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|st| {
            let state = match st["state"].as_str().unwrap_or("") {
                "succeeded" => "success",
                "failed" | "error" => "failure",
                "pending" => "pending",
                _ => "neutral",
            };
            let ctx = &st["context"];
            let name = match (ctx["genre"].as_str(), ctx["name"].as_str()) {
                (Some(g), Some(n)) if !g.is_empty() => format!("{g}/{n}"),
                (_, n) => n.unwrap_or("").to_string(),
            };
            Check {
                name,
                state: state.into(),
                url: st["targetUrl"].as_str().map(str::to_string),
                description: s(&st["description"]),
            }
        })
        .collect()
}

pub async fn ci_status(api: &Api, sha: &str) -> Result<CiStatus, AppError> {
    let v = api
        .get(&format!(
            "{}/commits/{sha}/statuses?latestOnly=true&{V}",
            base(api)
        ))
        .await?;
    Ok(combine(checks_from(&v)))
}

pub async fn detail(api: &Api, number: u64) -> Result<PrDetail, AppError> {
    let b = format!("{}/pullrequests/{number}", base(api));
    let pr = api.get(&format!("{b}?{V}")).await?;
    let threads = api.get(&format!("{b}/threads?{V}")).await?;
    let iterations = api.get(&format!("{b}/iterations?{V}")).await?;
    let last = iterations["value"]
        .as_array()
        .and_then(|a| a.iter().filter_map(|i| i["id"].as_u64()).max());
    let changes = match last {
        Some(n) => {
            api.get(&format!("{b}/iterations/{n}/changes?$top=500&{V}"))
                .await?
        }
        None => Value::Null,
    };
    Ok(map_detail(&pr, &threads, &changes, &api.repo.web_url))
}

pub fn map_detail(pr: &Value, threads: &Value, changes: &Value, web_url: &str) -> PrDetail {
    let state = match pr["status"].as_str().unwrap_or("") {
        "completed" => "merged",
        "abandoned" => "closed",
        _ => "open",
    };
    let files = changes["changeEntries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["item"]["gitObjectType"].as_str() != Some("tree"))
        .map(|c| {
            let kind = c["changeType"].as_str().unwrap_or("");
            PrFile {
                path: s(&c["item"]["path"]).trim_start_matches('/').to_string(),
                status: if kind.contains("add") {
                    "added"
                } else if kind.contains("delete") {
                    "removed"
                } else if kind.contains("rename") {
                    "renamed"
                } else {
                    "modified"
                }
                .into(),
                // The API gives no line counts.
                additions: 0,
                deletions: 0,
            }
        })
        .collect();
    let reviews = pr["reviewers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let state = match r["vote"].as_i64().unwrap_or(0) {
                10 | 5 => "approved",
                -5 | -10 => "changes_requested",
                _ => return None,
            };
            Some(Review {
                author: s(&r["displayName"]),
                state: state.into(),
                body: String::new(),
                submitted_at: String::new(),
            })
        })
        .collect();
    let comments = threads["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| !t["isDeleted"].as_bool().unwrap_or(false))
        .flat_map(|t| {
            let path = t["threadContext"]["filePath"]
                .as_str()
                .map(|p| p.trim_start_matches('/').to_string());
            let line = t["threadContext"]["rightFileStart"]["line"].as_u64();
            t["comments"]
                .as_array()
                .into_iter()
                .flatten()
                // Votes, pushes and the like come as "system" comments.
                .filter(|c| c["commentType"].as_str() != Some("system"))
                .filter(|c| !c["isDeleted"].as_bool().unwrap_or(false))
                .map(move |c| Comment {
                    author: s(&c["author"]["displayName"]),
                    body: s(&c["content"]),
                    created_at: s(&c["publishedDate"]),
                    path: path.clone(),
                    line,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    PrDetail {
        pr: to_pull_request(pr, web_url),
        body: s(&pr["description"]),
        state: state.into(),
        files,
        reviews,
        comments,
        ci: combine(Vec::new()),
    }
}

/// The signed-in user: (id, display name).
pub async fn me(api: &Api) -> Result<(String, String), AppError> {
    let v = api.get("/_apis/connectionData").await?;
    let user = &v["authenticatedUser"];
    Ok((s(&user["id"]), s(&user["providerDisplayName"])))
}

pub async fn submit_review(
    api: &Api,
    number: u64,
    event: ReviewEvent,
    body: &str,
) -> Result<(), AppError> {
    let vote = match event {
        ReviewEvent::Approve => Some(10),
        ReviewEvent::RequestChanges => Some(-5),
        ReviewEvent::Comment if body.trim().is_empty() => {
            return Err(AppError::Other("Write a comment first".into()));
        }
        ReviewEvent::Comment => None,
    };
    if let Some(vote) = vote {
        let (id, _) = me(api).await?;
        api.put(
            &format!("{}/pullrequests/{number}/reviewers/{id}?{V}", base(api)),
            json!({ "vote": vote }),
        )
        .await?;
    }
    if !body.trim().is_empty() {
        add_comment(api, number, body).await?;
    }
    Ok(())
}

pub async fn add_comment(api: &Api, number: u64, body: &str) -> Result<(), AppError> {
    api.post(
        &format!("{}/pullrequests/{number}/threads?{V}", base(api)),
        json!({ "comments": [{ "content": body, "commentType": 1 }], "status": 1 }),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::forge::{mock, ForgeKind};

    fn pr_json() -> Value {
        json!({
            "pullRequestId": 31, "title": "Export CSV", "isDraft": false, "status": "active",
            "createdBy": {"displayName": "Bo Díaz"},
            "sourceRefName": "refs/heads/feature/csv", "targetRefName": "refs/heads/main",
            "lastMergeSourceCommit": {"commitId": "abc"},
            "creationDate": "2026-01-02T00:00:00Z", "description": "Adds it",
            "reviewers": [
                {"displayName": "Ana", "vote": 0},
                {"displayName": "Cy", "vote": 10},
                {"displayName": "[Web]\\Web Team", "vote": 0, "isContainer": true},
                {"displayName": "Eva", "vote": -5}
            ]
        })
    }

    #[test]
    fn maps_pull_requests_and_details() {
        let web = "https://dev.azure.com/acme/Big%20Web/_git/app";
        let pr = to_pull_request(&pr_json(), web);
        assert_eq!(pr.number, 31);
        assert_eq!(pr.html_url, format!("{web}/pullrequest/31"));
        assert_eq!(
            (pr.head_ref.as_str(), pr.base_ref.as_str()),
            ("feature/csv", "main")
        );
        assert_eq!(pr.head_sha.as_deref(), Some("abc"));
        assert!(pr.same_repo);
        assert_eq!(pr.reviewers, vec!["Ana"]);
        let fork = to_pull_request(
            &json!({"forkSource": {"repository": {"remoteUrl": "https://dev.azure.com/bo/p/_git/app"}}}),
            web,
        );
        assert!(!fork.same_repo);

        let threads = json!({"value": [
            {"comments": [{"author": {"displayName": "Cy"}, "content": "Nice", "publishedDate": "d", "commentType": "text"},
                          {"author": {"displayName": "Cy"}, "content": "Cy voted 10", "commentType": "system"}]},
            {"threadContext": {"filePath": "/src/a.rs", "rightFileStart": {"line": 4}},
             "comments": [{"author": {"displayName": "Eva"}, "content": "Why?", "commentType": "text"}]},
            {"isDeleted": true, "comments": [{"content": "gone"}]}
        ]});
        let changes = json!({"changeEntries": [
            {"item": {"path": "/src/a.rs"}, "changeType": "edit"},
            {"item": {"path": "/src/new.rs"}, "changeType": "add"},
            {"item": {"path": "/src", "gitObjectType": "tree"}, "changeType": "edit"},
            {"item": {"path": "/old.rs"}, "changeType": "delete"}
        ]});
        let d = map_detail(&pr_json(), &threads, &changes, web);
        assert_eq!(d.state, "open");
        assert_eq!(d.body, "Adds it");
        assert_eq!(
            d.files
                .iter()
                .map(|f| (f.path.as_str(), f.status.as_str()))
                .collect::<Vec<_>>(),
            [
                ("src/a.rs", "modified"),
                ("src/new.rs", "added"),
                ("old.rs", "removed")
            ]
        );
        assert_eq!(
            d.reviews
                .iter()
                .map(|r| (r.author.as_str(), r.state.as_str()))
                .collect::<Vec<_>>(),
            [("Cy", "approved"), ("Eva", "changes_requested")]
        );
        assert_eq!(d.comments.len(), 2);
        assert_eq!(d.comments[1].path.as_deref(), Some("src/a.rs"));
        assert_eq!(d.comments[1].line, Some(4));

        let checks = checks_from(&json!({"value": [
            {"state": "succeeded", "context": {"genre": "continuous-integration", "name": "build"}, "targetUrl": "u"},
            {"state": "failed", "context": {"name": "lint"}},
            {"state": "notSet", "context": {"name": "x"}}
        ]}));
        assert_eq!(
            checks
                .iter()
                .map(|c| (c.name.as_str(), c.state.as_str()))
                .collect::<Vec<_>>(),
            [
                ("continuous-integration/build", "success"),
                ("lint", "failure"),
                ("x", "neutral")
            ]
        );
    }

    #[tokio::test]
    async fn talks_to_the_api() {
        let b = "/Big%20Web/_apis/git/repositories/app";
        let m = mock::serve(vec![
            (
                "GET",
                &format!("{b}/pullrequests"),
                200,
                json!({"value": [pr_json()]}),
            ),
            ("POST", &format!("{b}/pullrequests"), 201, pr_json()),
            (
                "GET",
                b,
                200,
                json!({"defaultBranch": "refs/heads/develop"}),
            ),
            (
                "GET",
                "/_apis/connectionData",
                200,
                json!({"authenticatedUser": {"id": "u-1", "providerDisplayName": "Ana"}}),
            ),
            (
                "PUT",
                &format!("{b}/pullrequests/31/reviewers/u-1"),
                200,
                json!({}),
            ),
            (
                "POST",
                &format!("{b}/pullrequests/31/threads"),
                200,
                json!({}),
            ),
        ]);
        let api = m.api(ForgeKind::Azure, "acme/Big Web", "app");
        assert_eq!(pull_requests(&api).await.unwrap()[0].number, 31);
        assert_eq!(default_branch(&api).await.unwrap(), "develop");
        let pr = NewPullRequest {
            title: "T".into(),
            body: "B".into(),
            head: "feature/csv".into(),
            base: "main".into(),
            draft: true,
        };
        create_pull_request(&api, &pr).await.unwrap();
        submit_review(&api, 31, ReviewEvent::Approve, "LGTM")
            .await
            .unwrap();
        let seen = m.seen.lock().unwrap().clone();
        assert!(seen[0].url.contains("searchCriteria.status=active"));
        assert!(seen[0].url.contains("api-version=7.1"));
        assert_eq!(
            seen[2].body,
            json!({"sourceRefName": "refs/heads/feature/csv", "targetRefName": "refs/heads/main",
                   "title": "T", "description": "B", "isDraft": true})
        );
        assert_eq!(seen[4].method, "PUT");
        assert_eq!(seen[4].body, json!({"vote": 10}));
        assert_eq!(seen[5].body["comments"][0]["content"], "LGTM");
        // A personal access token goes as the password of Basic auth.
        assert_eq!(seen[0].auth, "Basic OnRvaw==");
    }
}
