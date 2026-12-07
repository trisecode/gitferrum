//! GitHub REST API (v3).

use super::{
    combine, s, Api, Check, CiStatus, Comment, Issue, NewPullRequest, PrDetail, PrFile,
    PullRequest, Review, ReviewEvent,
};
use crate::error::AppError;
use serde_json::{json, Value};

fn base(api: &Api) -> String {
    format!("/repos/{}/{}", api.repo.owner, api.repo.name)
}

pub fn to_pull_request(v: &Value, full_name: &str) -> PullRequest {
    let head_repo = v["head"]["repo"]["full_name"].as_str().map(str::to_string);
    PullRequest {
        number: v["number"].as_u64().unwrap_or(0),
        title: s(&v["title"]),
        html_url: s(&v["html_url"]),
        draft: v["draft"].as_bool().unwrap_or(false),
        author: s(&v["user"]["login"]),
        head_ref: s(&v["head"]["ref"]),
        head_sha: v["head"]["sha"].as_str().map(str::to_string),
        same_repo: head_repo
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(full_name)),
        head_repo,
        base_ref: s(&v["base"]["ref"]),
        updated_at: s(&v["updated_at"]),
        reviewers: v["requested_reviewers"]
            .as_array()
            .map(|a| a.iter().map(|r| s(&r["login"])).collect())
            .unwrap_or_default(),
    }
}

pub async fn pull_requests(api: &Api) -> Result<Vec<PullRequest>, AppError> {
    let v = api
        .get(&format!(
            "{}/pulls?state=open&per_page=100&sort=updated&direction=desc",
            base(api)
        ))
        .await?;
    let full = api.repo.full_name();
    Ok(v.as_array()
        .map(|a| a.iter().map(|p| to_pull_request(p, &full)).collect())
        .unwrap_or_default())
}

pub async fn default_branch(api: &Api) -> Result<String, AppError> {
    let v = api.get(&base(api)).await?;
    Ok(v["default_branch"].as_str().unwrap_or("main").to_string())
}

pub async fn create_pull_request(api: &Api, pr: &NewPullRequest) -> Result<PullRequest, AppError> {
    let body = json!({
        "title": pr.title, "body": pr.body, "head": pr.head, "base": pr.base, "draft": pr.draft,
    });
    let v = api.post(&format!("{}/pulls", base(api)), body).await?;
    Ok(to_pull_request(&v, &api.repo.full_name()))
}

/// Check runs (GitHub Actions and apps) and commit statuses (older CI).
pub fn checks_from(check_runs: &Value, statuses: &Value) -> Vec<Check> {
    let mut out = Vec::new();
    for c in check_runs["check_runs"].as_array().into_iter().flatten() {
        let state = if c["status"].as_str() != Some("completed") {
            "pending"
        } else {
            match c["conclusion"].as_str().unwrap_or("") {
                "success" => "success",
                "failure" | "timed_out" | "action_required" | "startup_failure" => "failure",
                _ => "neutral",
            }
        };
        out.push(Check {
            name: s(&c["name"]),
            state: state.into(),
            url: c["html_url"].as_str().map(str::to_string),
            description: s(&c["output"]["title"]),
        });
    }
    for st in statuses["statuses"].as_array().into_iter().flatten() {
        let state = match st["state"].as_str().unwrap_or("") {
            "success" => "success",
            "failure" | "error" => "failure",
            _ => "pending",
        };
        out.push(Check {
            name: s(&st["context"]),
            state: state.into(),
            url: st["target_url"].as_str().map(str::to_string),
            description: s(&st["description"]),
        });
    }
    out
}

pub async fn ci_status(api: &Api, sha: &str) -> Result<CiStatus, AppError> {
    let runs = api
        .get(&format!(
            "{}/commits/{sha}/check-runs?per_page=100",
            base(api)
        ))
        .await?;
    let statuses = api
        .get(&format!("{}/commits/{sha}/status", base(api)))
        .await?;
    Ok(combine(checks_from(&runs, &statuses)))
}

fn review_state(state: &str) -> Option<&'static str> {
    match state {
        "APPROVED" => Some("approved"),
        "CHANGES_REQUESTED" => Some("changes_requested"),
        "COMMENTED" => Some("commented"),
        _ => None, // DISMISSED, PENDING
    }
}

pub async fn detail(api: &Api, number: u64) -> Result<PrDetail, AppError> {
    let b = base(api);
    let pr = api.get(&format!("{b}/pulls/{number}")).await?;
    let files = api
        .get(&format!("{b}/pulls/{number}/files?per_page=100"))
        .await?;
    let reviews = api
        .get(&format!("{b}/pulls/{number}/reviews?per_page=100"))
        .await?;
    let comments = api
        .get(&format!("{b}/issues/{number}/comments?per_page=100"))
        .await?;
    let line_comments = api
        .get(&format!("{b}/pulls/{number}/comments?per_page=100"))
        .await?;
    Ok(map_detail(
        &pr,
        &files,
        &reviews,
        &comments,
        &line_comments,
        &api.repo.full_name(),
    ))
}

pub fn map_detail(
    pr: &Value,
    files: &Value,
    reviews: &Value,
    comments: &Value,
    line_comments: &Value,
    full_name: &str,
) -> PrDetail {
    let state = if pr["merged"].as_bool().unwrap_or(false) || !pr["merged_at"].is_null() {
        "merged"
    } else if pr["state"].as_str() == Some("closed") {
        "closed"
    } else {
        "open"
    };
    let mut all_comments: Vec<Comment> = comments
        .as_array()
        .into_iter()
        .flatten()
        .chain(line_comments.as_array().into_iter().flatten())
        .map(|c| Comment {
            author: s(&c["user"]["login"]),
            body: s(&c["body"]),
            created_at: s(&c["created_at"]),
            path: c["path"].as_str().map(str::to_string),
            line: c["line"].as_u64().or(c["original_line"].as_u64()),
        })
        .collect();
    all_comments.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    PrDetail {
        pr: to_pull_request(pr, full_name),
        body: s(&pr["body"]),
        state: state.into(),
        files: files
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| PrFile {
                path: s(&f["filename"]),
                status: s(&f["status"]),
                additions: f["additions"].as_u64().unwrap_or(0),
                deletions: f["deletions"].as_u64().unwrap_or(0),
            })
            .collect(),
        reviews: reviews
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                Some(Review {
                    author: s(&r["user"]["login"]),
                    state: review_state(r["state"].as_str()?)?.into(),
                    body: s(&r["body"]),
                    submitted_at: s(&r["submitted_at"]),
                })
            })
            .collect(),
        comments: all_comments,
        ci: combine(Vec::new()),
    }
}

pub async fn submit_review(
    api: &Api,
    number: u64,
    event: ReviewEvent,
    body: &str,
) -> Result<(), AppError> {
    let event = match event {
        ReviewEvent::Approve => "APPROVE",
        ReviewEvent::RequestChanges => "REQUEST_CHANGES",
        ReviewEvent::Comment => "COMMENT",
    };
    api.post(
        &format!("{}/pulls/{number}/reviews", base(api)),
        json!({ "event": event, "body": body }),
    )
    .await?;
    Ok(())
}

pub async fn add_comment(api: &Api, number: u64, body: &str) -> Result<(), AppError> {
    api.post(
        &format!("{}/issues/{number}/comments", base(api)),
        json!({ "body": body }),
    )
    .await?;
    Ok(())
}

pub fn to_issues(v: &Value) -> Vec<Issue> {
    v.as_array()
        .into_iter()
        .flatten()
        // The issues endpoint also lists pull requests.
        .filter(|i| i["pull_request"].is_null())
        .map(|i| Issue {
            number: i["number"].as_u64().unwrap_or(0),
            title: s(&i["title"]),
            html_url: s(&i["html_url"]),
            author: s(&i["user"]["login"]),
            labels: i["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| s(&l["name"]))
                .collect(),
            assignees: i["assignees"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| s(&a["login"]))
                .collect(),
            updated_at: s(&i["updated_at"]),
        })
        .collect()
}

pub async fn issues(api: &Api) -> Result<Vec<Issue>, AppError> {
    let v = api
        .get(&format!(
            "{}/issues?state=open&per_page=100&sort=updated",
            base(api)
        ))
        .await?;
    Ok(to_issues(&v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::forge::{mock, ForgeKind};

    fn pr_json() -> Value {
        json!({
            "number": 12, "title": "Fix", "html_url": "https://github.com/org/repo/pull/12", "draft": true,
            "user": {"login": "ana"}, "updated_at": "2026-01-01T00:00:00Z", "body": "Why",
            "state": "open", "merged_at": null,
            "head": {"ref": "fix", "sha": "abc", "repo": {"full_name": "org/repo"}}, "base": {"ref": "main"}
        })
    }

    #[test]
    fn maps_checks() {
        let runs = json!({"check_runs": [
            {"name": "build", "status": "completed", "conclusion": "success", "html_url": "u1", "output": {"title": "ok"}},
            {"name": "lint", "status": "in_progress", "conclusion": null},
            {"name": "e2e", "status": "completed", "conclusion": "timed_out"},
            {"name": "skip", "status": "completed", "conclusion": "skipped"}
        ]});
        let statuses =
            json!({"statuses": [{"context": "ci/legacy", "state": "error", "target_url": "u2"}]});
        let c = checks_from(&runs, &statuses);
        let states: Vec<&str> = c.iter().map(|c| c.state.as_str()).collect();
        assert_eq!(
            states,
            ["success", "pending", "failure", "neutral", "failure"]
        );
        assert_eq!(c[0].url.as_deref(), Some("u1"));
        assert_eq!(c[4].name, "ci/legacy");
    }

    #[test]
    fn maps_detail_and_issues() {
        let d = map_detail(
            &pr_json(),
            &json!([{"filename": "a.rs", "status": "modified", "additions": 3, "deletions": 1}]),
            &json!([
                {"user": {"login": "bo"}, "state": "APPROVED", "body": "", "submitted_at": "2"},
                {"user": {"login": "cy"}, "state": "DISMISSED"}
            ]),
            &json!([{"user": {"login": "bo"}, "body": "nice", "created_at": "3"}]),
            &json!([{"user": {"login": "cy"}, "body": "here", "created_at": "1", "path": "a.rs", "line": 4}]),
            "org/repo",
        );
        assert_eq!(d.state, "open");
        assert_eq!(d.pr.head_sha.as_deref(), Some("abc"));
        assert!(d.pr.same_repo && d.pr.draft);
        assert_eq!(d.files[0].additions, 3);
        assert_eq!(d.reviews.len(), 1);
        assert_eq!(d.reviews[0].state, "approved");
        // Sorted by time, line comments included.
        assert_eq!(d.comments[0].path.as_deref(), Some("a.rs"));
        assert_eq!(d.comments[0].line, Some(4));
        assert_eq!(d.comments[1].body, "nice");

        let issues = to_issues(&json!([
            {"number": 5, "title": "Bug", "html_url": "h", "user": {"login": "a"}, "labels": [{"name": "bug"}], "assignees": [{"login": "b"}], "updated_at": "t"},
            {"number": 6, "title": "PR", "pull_request": {"url": "x"}}
        ]));
        assert_eq!(issues.len(), 1);
        assert_eq!(
            (
                issues[0].labels[0].as_str(),
                issues[0].assignees[0].as_str()
            ),
            ("bug", "b")
        );
    }

    #[tokio::test]
    async fn talks_to_the_api() {
        let m = mock::serve(vec![
            ("GET", "/repos/org/repo/pulls", 200, json!([pr_json()])),
            (
                "GET",
                "/repos/org/repo/commits/abc/check-runs",
                200,
                json!({"check_runs": [{"name": "b", "status": "completed", "conclusion": "failure"}]}),
            ),
            (
                "GET",
                "/repos/org/repo/commits/abc/status",
                200,
                json!({"statuses": []}),
            ),
            ("POST", "/repos/org/repo/pulls/12/reviews", 200, json!({})),
            ("POST", "/repos/org/repo/issues/12/comments", 201, json!({})),
            ("GET", "/repos/org/repo/issues", 200, json!([])),
            (
                "POST",
                "/repos/org/repo/pulls",
                422,
                json!({"message": "Validation Failed", "errors": [{"message": "exists"}]}),
            ),
            (
                "GET",
                "/repos/org/repo",
                401,
                json!({"message": "Bad credentials"}),
            ),
        ]);
        let api = m.api(ForgeKind::Github, "org", "repo");

        let prs = pull_requests(&api).await.unwrap();
        assert_eq!(prs[0].number, 12);
        assert_eq!(ci_status(&api, "abc").await.unwrap().state, "failure");
        submit_review(&api, 12, ReviewEvent::RequestChanges, "please")
            .await
            .unwrap();
        add_comment(&api, 12, "hi").await.unwrap();
        assert!(issues(&api).await.unwrap().is_empty());

        let err = create_pull_request(
            &api,
            &NewPullRequest {
                title: "t".into(),
                body: String::new(),
                head: "fix".into(),
                base: "main".into(),
                draft: false,
            },
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("Validation Failed (exists)"),
            "{err}"
        );
        let err = default_branch(&api).await.unwrap_err();
        assert!(matches!(
            err,
            AppError::Network {
                code: "auth-required",
                ..
            }
        ));

        let seen = m.requests();
        assert!(seen.iter().all(|r| r.auth == "Bearer tok"));
        let review = seen.iter().find(|r| r.url.ends_with("/reviews")).unwrap();
        assert_eq!(
            review.body,
            json!({"event": "REQUEST_CHANGES", "body": "please"})
        );
    }
}
