//! Bitbucket Cloud REST API (2.0).

use super::{
    combine, s, Api, Check, CiStatus, Comment, Issue, NewPullRequest, PrDetail, PrFile,
    PullRequest, Review, ReviewEvent,
};
use crate::error::AppError;
use serde_json::{json, Value};

fn base(api: &Api) -> String {
    format!("/repositories/{}/{}", api.repo.owner, api.repo.name)
}

fn user(v: &Value) -> String {
    v["nickname"]
        .as_str()
        .or(v["display_name"].as_str())
        .unwrap_or("")
        .to_string()
}

pub fn to_pull_request(v: &Value, full_name: &str) -> PullRequest {
    let head_repo = v["source"]["repository"]["full_name"]
        .as_str()
        .map(str::to_string);
    PullRequest {
        number: v["id"].as_u64().unwrap_or(0),
        title: s(&v["title"]),
        html_url: s(&v["links"]["html"]["href"]),
        draft: v["draft"].as_bool().unwrap_or(false),
        author: user(&v["author"]),
        head_ref: s(&v["source"]["branch"]["name"]),
        head_sha: v["source"]["commit"]["hash"].as_str().map(str::to_string),
        same_repo: head_repo
            .as_deref()
            .is_none_or(|h| h.eq_ignore_ascii_case(full_name)),
        head_repo,
        base_ref: s(&v["destination"]["branch"]["name"]),
        updated_at: s(&v["updated_on"]),
        reviewers: v["reviewers"]
            .as_array()
            .map(|a| a.iter().map(user).collect())
            .unwrap_or_default(),
    }
}

pub async fn pull_requests(api: &Api) -> Result<Vec<PullRequest>, AppError> {
    let v = api
        .get(&format!(
            "{}/pullrequests?state=OPEN&pagelen=50&sort=-updated_on",
            base(api)
        ))
        .await?;
    let full = api.repo.full_name();
    Ok(v["values"]
        .as_array()
        .map(|a| a.iter().map(|p| to_pull_request(p, &full)).collect())
        .unwrap_or_default())
}

pub async fn default_branch(api: &Api) -> Result<String, AppError> {
    let v = api.get(&base(api)).await?;
    Ok(v["mainbranch"]["name"]
        .as_str()
        .unwrap_or("main")
        .to_string())
}

pub async fn create_pull_request(api: &Api, pr: &NewPullRequest) -> Result<PullRequest, AppError> {
    let body = json!({
        "title": pr.title,
        "description": pr.body,
        "source": {"branch": {"name": pr.head}},
        "destination": {"branch": {"name": pr.base}},
        "draft": pr.draft,
    });
    let v = api
        .post(&format!("{}/pullrequests", base(api)), body)
        .await?;
    Ok(to_pull_request(&v, &api.repo.full_name()))
}

pub fn checks_from(statuses: &Value) -> Vec<Check> {
    statuses["values"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|st| {
            let state = match st["state"].as_str().unwrap_or("") {
                "SUCCESSFUL" => "success",
                "FAILED" => "failure",
                "STOPPED" => "neutral",
                _ => "pending",
            };
            Check {
                name: st["name"]
                    .as_str()
                    .or(st["key"].as_str())
                    .unwrap_or("")
                    .to_string(),
                state: state.into(),
                url: st["url"].as_str().map(str::to_string),
                description: s(&st["description"]),
            }
        })
        .collect()
}

pub async fn ci_status(api: &Api, sha: &str) -> Result<CiStatus, AppError> {
    let v = api
        .get(&format!("{}/commit/{sha}/statuses?pagelen=100", base(api)))
        .await?;
    Ok(combine(checks_from(&v)))
}

pub async fn detail(api: &Api, number: u64) -> Result<PrDetail, AppError> {
    let b = format!("{}/pullrequests/{number}", base(api));
    let pr = api.get(&b).await?;
    let diffstat = api.get(&format!("{b}/diffstat?pagelen=100")).await?;
    let comments = api.get(&format!("{b}/comments?pagelen=100")).await?;
    Ok(map_detail(&pr, &diffstat, &comments, &api.repo.full_name()))
}

pub fn map_detail(pr: &Value, diffstat: &Value, comments: &Value, full_name: &str) -> PrDetail {
    let state = match pr["state"].as_str().unwrap_or("") {
        "MERGED" => "merged",
        "DECLINED" | "SUPERSEDED" => "closed",
        _ => "open",
    };
    let files = diffstat["values"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| PrFile {
            path: f["new"]["path"]
                .as_str()
                .or(f["old"]["path"].as_str())
                .unwrap_or("")
                .to_string(),
            status: s(&f["status"]),
            additions: f["lines_added"].as_u64().unwrap_or(0),
            deletions: f["lines_removed"].as_u64().unwrap_or(0),
        })
        .collect();
    let reviews = pr["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let state = match p["state"].as_str() {
                Some("approved") => "approved",
                Some("changes_requested") => "changes_requested",
                _ if p["approved"].as_bool() == Some(true) => "approved",
                _ => return None,
            };
            Some(Review {
                author: user(&p["user"]),
                state: state.into(),
                body: String::new(),
                submitted_at: s(&p["participated_on"]),
            })
        })
        .collect();
    let comments = comments["values"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c["deleted"].as_bool().unwrap_or(false))
        .map(|c| Comment {
            author: user(&c["user"]),
            body: s(&c["content"]["raw"]),
            created_at: s(&c["created_on"]),
            path: c["inline"]["path"].as_str().map(str::to_string),
            line: c["inline"]["to"].as_u64(),
        })
        .collect();
    PrDetail {
        pr: to_pull_request(pr, full_name),
        body: s(&pr["description"]),
        state: state.into(),
        files,
        reviews,
        comments,
        ci: combine(Vec::new()),
    }
}

pub async fn submit_review(
    api: &Api,
    number: u64,
    event: ReviewEvent,
    body: &str,
) -> Result<(), AppError> {
    let b = format!("{}/pullrequests/{number}", base(api));
    match event {
        ReviewEvent::Approve => {
            api.post(&format!("{b}/approve"), json!({})).await?;
        }
        ReviewEvent::RequestChanges => {
            api.post(&format!("{b}/request-changes"), json!({})).await?;
        }
        ReviewEvent::Comment if body.trim().is_empty() => {
            return Err(AppError::Other("Write a comment first".into()));
        }
        ReviewEvent::Comment => {}
    }
    if !body.trim().is_empty() {
        add_comment(api, number, body).await?;
    }
    Ok(())
}

pub async fn add_comment(api: &Api, number: u64, body: &str) -> Result<(), AppError> {
    api.post(
        &format!("{}/pullrequests/{number}/comments", base(api)),
        json!({ "content": { "raw": body } }),
    )
    .await?;
    Ok(())
}

pub fn to_issues(v: &Value) -> Vec<Issue> {
    v["values"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|i| Issue {
            number: i["id"].as_u64().unwrap_or(0),
            title: s(&i["title"]),
            html_url: s(&i["links"]["html"]["href"]),
            author: user(&i["reporter"]),
            labels: [s(&i["kind"]), s(&i["priority"])]
                .into_iter()
                .filter(|l| !l.is_empty())
                .collect(),
            assignees: i["assignee"]
                .is_object()
                .then(|| user(&i["assignee"]))
                .into_iter()
                .collect(),
            updated_at: s(&i["updated_on"]),
        })
        .collect()
}

/// Open issues; empty when the repository's issue tracker is off.
pub async fn issues(api: &Api) -> Result<Vec<Issue>, AppError> {
    let q = "q=state%3D%22new%22%20OR%20state%3D%22open%22&sort=-updated_on&pagelen=50";
    let v = api
        .get_optional(&format!("{}/issues?{q}", base(api)))
        .await?;
    Ok(v.map(|v| to_issues(&v)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::forge::{mock, ForgeKind};

    fn pr_json() -> Value {
        json!({
            "id": 9, "title": "Fix", "links": {"html": {"href": "h"}}, "author": {"display_name": "Ana", "nickname": "ana"},
            "source": {"branch": {"name": "fix"}, "commit": {"hash": "abc"}, "repository": {"full_name": "other/app"}},
            "destination": {"branch": {"name": "main"}}, "updated_on": "t", "state": "OPEN", "description": "D",
            "participants": [
                {"user": {"nickname": "bo"}, "approved": true, "state": "approved"},
                {"user": {"nickname": "cy"}, "approved": false, "state": "changes_requested"},
                {"user": {"nickname": "di"}, "approved": false, "state": null}
            ]
        })
    }

    #[test]
    fn maps_payloads() {
        let pr = to_pull_request(&pr_json(), "ws/app");
        assert_eq!((pr.number, pr.same_repo), (9, false));
        assert_eq!(pr.head_repo.as_deref(), Some("other/app"));
        assert_eq!(pr.author, "ana");

        let d = map_detail(
            &pr_json(),
            &json!({"values": [{"status": "modified", "new": {"path": "a"}, "lines_added": 2, "lines_removed": 0},
                               {"status": "removed", "new": null, "old": {"path": "b"}, "lines_added": 0, "lines_removed": 5}]}),
            &json!({"values": [{"user": {"nickname": "bo"}, "content": {"raw": "ok"}, "created_on": "1", "inline": {"path": "a", "to": 3}},
                               {"deleted": true, "content": {"raw": "x"}}]}),
            "ws/app",
        );
        assert_eq!(d.files[1].path, "b");
        assert_eq!(d.reviews.len(), 2);
        assert_eq!(d.reviews[1].state, "changes_requested");
        assert_eq!(d.comments.len(), 1);
        assert_eq!(d.comments[0].line, Some(3));

        let c = checks_from(
            &json!({"values": [{"key": "build", "state": "INPROGRESS"}, {"name": "t", "state": "SUCCESSFUL"}]}),
        );
        assert_eq!(c[0].name, "build");
        assert_eq!(combine(c).state, "pending");

        let i = to_issues(
            &json!({"values": [{"id": 2, "title": "T", "kind": "bug", "priority": "major", "reporter": {"nickname": "a"}, "assignee": null}]}),
        );
        assert_eq!(i[0].labels, vec!["bug", "major"]);
        assert!(i[0].assignees.is_empty());
    }

    #[tokio::test]
    async fn talks_to_the_api_with_an_app_password() {
        let p = "/repositories/ws/app";
        let m = mock::serve(vec![
            (
                "GET",
                &format!("{p}/pullrequests"),
                200,
                json!({"values": [pr_json()]}),
            ),
            (
                "POST",
                &format!("{p}/pullrequests/9/request-changes"),
                200,
                json!({}),
            ),
            (
                "POST",
                &format!("{p}/pullrequests/9/comments"),
                201,
                json!({}),
            ),
            ("GET", p, 200, json!({"mainbranch": {"name": "develop"}})),
        ]);
        let api = m.api_with(ForgeKind::Bitbucket, "ws", "app", "ana", "app-pass");
        assert_eq!(
            pull_requests(&api).await.unwrap()[0].head_sha.as_deref(),
            Some("abc")
        );
        assert_eq!(default_branch(&api).await.unwrap(), "develop");
        submit_review(&api, 9, ReviewEvent::RequestChanges, "see inline")
            .await
            .unwrap();
        assert!(issues(&api).await.unwrap().is_empty());

        let seen = m.requests();
        // Basic auth: base64("ana:app-pass")
        assert!(
            seen.iter().all(|r| r.auth == "Basic YW5hOmFwcC1wYXNz"),
            "{:?}",
            seen[0].auth
        );
        let comment = seen.iter().find(|r| r.url.ends_with("/comments")).unwrap();
        assert_eq!(comment.body, json!({"content": {"raw": "see inline"}}));
    }
}
