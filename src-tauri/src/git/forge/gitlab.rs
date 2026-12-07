//! GitLab REST API (v4), gitlab.com or self-hosted. Merge requests are
//! numbered by their `iid` (the number shown in the UI).

use super::{
    combine, s, Api, Check, CiStatus, Comment, Issue, NewPullRequest, PrDetail, PrFile,
    PullRequest, Review, ReviewEvent,
};
use crate::error::AppError;
use serde_json::{json, Value};

/// `/projects/group%2Fsub%2Fname`
fn base(api: &Api) -> String {
    format!("/projects/{}", encode(&api.repo.full_name()))
}

fn encode(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn to_pull_request(v: &Value) -> PullRequest {
    let same_repo = v["source_project_id"] == v["target_project_id"];
    PullRequest {
        number: v["iid"].as_u64().unwrap_or(0),
        title: s(&v["title"]),
        html_url: s(&v["web_url"]),
        draft: v["draft"]
            .as_bool()
            .or(v["work_in_progress"].as_bool())
            .unwrap_or(false),
        author: s(&v["author"]["username"]),
        head_ref: s(&v["source_branch"]),
        head_sha: v["sha"].as_str().map(str::to_string),
        head_repo: None,
        same_repo,
        base_ref: s(&v["target_branch"]),
        updated_at: s(&v["updated_at"]),
        reviewers: v["reviewers"]
            .as_array()
            .map(|a| a.iter().map(|r| s(&r["username"])).collect())
            .unwrap_or_default(),
    }
}

pub async fn pull_requests(api: &Api) -> Result<Vec<PullRequest>, AppError> {
    let v = api
        .get(&format!(
            "{}/merge_requests?state=opened&per_page=100&order_by=updated_at",
            base(api)
        ))
        .await?;
    Ok(v.as_array()
        .map(|a| a.iter().map(to_pull_request).collect())
        .unwrap_or_default())
}

pub async fn default_branch(api: &Api) -> Result<String, AppError> {
    let v = api.get(&base(api)).await?;
    Ok(v["default_branch"].as_str().unwrap_or("main").to_string())
}

pub async fn create_pull_request(api: &Api, pr: &NewPullRequest) -> Result<PullRequest, AppError> {
    // Drafts are marked by the title.
    let title = if pr.draft && !pr.title.to_lowercase().starts_with("draft:") {
        format!("Draft: {}", pr.title)
    } else {
        pr.title.clone()
    };
    let body = json!({
        "source_branch": pr.head, "target_branch": pr.base, "title": title, "description": pr.body,
    });
    let v = api
        .post(&format!("{}/merge_requests", base(api)), body)
        .await?;
    Ok(to_pull_request(&v))
}

pub fn checks_from(statuses: &Value) -> Vec<Check> {
    statuses
        .as_array()
        .into_iter()
        .flatten()
        .map(|st| {
            let state = match st["status"].as_str().unwrap_or("") {
                "success" => "success",
                "failed" => "failure",
                "canceled" | "skipped" | "manual" => "neutral",
                _ => "pending",
            };
            Check {
                name: s(&st["name"]),
                state: state.into(),
                url: st["target_url"].as_str().map(str::to_string),
                description: s(&st["description"]),
            }
        })
        .collect()
}

pub async fn ci_status(api: &Api, sha: &str) -> Result<CiStatus, AppError> {
    let v = api
        .get(&format!(
            "{}/repository/commits/{sha}/statuses?per_page=100",
            base(api)
        ))
        .await?;
    Ok(combine(checks_from(&v)))
}

/// Lines added / removed in a unified diff body.
fn count_lines(diff: &str) -> (u64, u64) {
    diff.lines().fold((0, 0), |(a, d), l| {
        if l.starts_with('+') && !l.starts_with("+++") {
            (a + 1, d)
        } else if l.starts_with('-') && !l.starts_with("---") {
            (a, d + 1)
        } else {
            (a, d)
        }
    })
}

pub async fn detail(api: &Api, number: u64) -> Result<PrDetail, AppError> {
    let b = format!("{}/merge_requests/{number}", base(api));
    let mr = api.get(&b).await?;
    let diffs = api.get(&format!("{b}/diffs?per_page=100")).await?;
    let approvals = api.get_optional(&format!("{b}/approvals")).await?;
    let notes = api.get(&format!("{b}/notes?sort=asc&per_page=100")).await?;
    Ok(map_detail(&mr, &diffs, approvals.as_ref(), &notes))
}

pub fn map_detail(mr: &Value, diffs: &Value, approvals: Option<&Value>, notes: &Value) -> PrDetail {
    let state = match mr["state"].as_str().unwrap_or("") {
        "merged" => "merged",
        "closed" => "closed",
        _ => "open",
    };
    let files = diffs
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            let (additions, deletions) = count_lines(d["diff"].as_str().unwrap_or(""));
            let status = if d["new_file"].as_bool() == Some(true) {
                "added"
            } else if d["deleted_file"].as_bool() == Some(true) {
                "removed"
            } else if d["renamed_file"].as_bool() == Some(true) {
                "renamed"
            } else {
                "modified"
            };
            PrFile {
                path: s(&d["new_path"]),
                status: status.into(),
                additions,
                deletions,
            }
        })
        .collect();
    let reviews = approvals
        .and_then(|a| a["approved_by"].as_array())
        .into_iter()
        .flatten()
        .map(|a| Review {
            author: s(&a["user"]["username"]),
            state: "approved".into(),
            body: String::new(),
            submitted_at: String::new(),
        })
        .collect();
    let comments = notes
        .as_array()
        .into_iter()
        .flatten()
        // System notes: "added 1 commit", "approved this merge request"…
        .filter(|n| !n["system"].as_bool().unwrap_or(false))
        .map(|n| Comment {
            author: s(&n["author"]["username"]),
            body: s(&n["body"]),
            created_at: s(&n["created_at"]),
            path: n["position"]["new_path"].as_str().map(str::to_string),
            line: n["position"]["new_line"].as_u64(),
        })
        .collect();
    PrDetail {
        pr: to_pull_request(mr),
        body: s(&mr["description"]),
        state: state.into(),
        files,
        reviews,
        comments,
        ci: combine(Vec::new()),
    }
}

/// GitLab has approvals but no "request changes": that one, like a plain
/// review comment, becomes a note.
pub async fn submit_review(
    api: &Api,
    number: u64,
    event: ReviewEvent,
    body: &str,
) -> Result<(), AppError> {
    let b = format!("{}/merge_requests/{number}", base(api));
    if event == ReviewEvent::Approve {
        api.post(&format!("{b}/approve"), json!({})).await?;
        if body.trim().is_empty() {
            return Ok(());
        }
    }
    if body.trim().is_empty() {
        return Err(AppError::Other("Write a comment first".into()));
    }
    api.post(&format!("{b}/notes"), json!({ "body": body }))
        .await?;
    Ok(())
}

pub async fn add_comment(api: &Api, number: u64, body: &str) -> Result<(), AppError> {
    api.post(
        &format!("{}/merge_requests/{number}/notes", base(api)),
        json!({ "body": body }),
    )
    .await?;
    Ok(())
}

pub fn to_issues(v: &Value) -> Vec<Issue> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|i| Issue {
            number: i["iid"].as_u64().unwrap_or(0),
            title: s(&i["title"]),
            html_url: s(&i["web_url"]),
            author: s(&i["author"]["username"]),
            labels: i["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|l| {
                    l.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| s(&l["name"]))
                })
                .collect(),
            assignees: i["assignees"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| s(&a["username"]))
                .collect(),
            updated_at: s(&i["updated_at"]),
        })
        .collect()
}

pub async fn issues(api: &Api) -> Result<Vec<Issue>, AppError> {
    let v = api
        .get_optional(&format!(
            "{}/issues?state=opened&per_page=100&order_by=updated_at",
            base(api)
        ))
        .await?;
    Ok(v.map(|v| to_issues(&v)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::forge::{mock, ForgeKind};

    fn mr_json() -> Value {
        json!({
            "iid": 4, "title": "Draft: Add x", "web_url": "w", "draft": true, "author": {"username": "ana"},
            "source_branch": "feat", "target_branch": "main", "sha": "abc", "updated_at": "t",
            "source_project_id": 9, "target_project_id": 1, "state": "opened", "description": "Desc"
        })
    }

    #[test]
    fn maps_merge_requests() {
        let pr = to_pull_request(&mr_json());
        assert_eq!((pr.number, pr.draft, pr.same_repo), (4, true, false));
        assert_eq!(
            (pr.head_ref.as_str(), pr.base_ref.as_str()),
            ("feat", "main")
        );
        assert_eq!(encode("group/sub/proj"), "group%2Fsub%2Fproj");
    }

    #[test]
    fn maps_detail_checks_and_issues() {
        let d = map_detail(
            &mr_json(),
            &json!([
                {"new_path": "a.rs", "new_file": false, "diff": "@@ -1 +1,2 @@\n-a\n+b\n+c\n"},
                {"new_path": "n.rs", "new_file": true, "diff": "+x\n"}
            ]),
            Some(&json!({"approved_by": [{"user": {"username": "bo"}}]})),
            &json!([
                {"system": true, "body": "added 1 commit", "author": {"username": "ana"}},
                {"system": false, "body": "line", "author": {"username": "bo"}, "created_at": "1",
                 "position": {"new_path": "a.rs", "new_line": 2}}
            ]),
        );
        assert_eq!(d.state, "open");
        assert_eq!((d.files[0].additions, d.files[0].deletions), (2, 1));
        assert_eq!(d.files[1].status, "added");
        assert_eq!(d.reviews[0].author, "bo");
        assert_eq!(d.comments.len(), 1);
        assert_eq!(d.comments[0].line, Some(2));

        let c = checks_from(&json!([
            {"name": "test", "status": "failed"}, {"name": "deploy", "status": "manual"}, {"name": "lint", "status": "running"}
        ]));
        assert_eq!(combine(c).state, "failure");

        let i = to_issues(
            &json!([{"iid": 3, "title": "T", "labels": ["bug"], "assignees": [{"username": "z"}], "author": {"username": "a"}}]),
        );
        assert_eq!((i[0].number, i[0].labels[0].as_str()), (3, "bug"));
    }

    #[tokio::test]
    async fn talks_to_the_api() {
        let p = "/projects/grp%2Fsub%2Fapp";
        let m = mock::serve(vec![
            (
                "GET",
                &format!("{p}/merge_requests"),
                200,
                json!([mr_json()]),
            ),
            (
                "POST",
                &format!("{p}/merge_requests"),
                201,
                json!(mr_json()),
            ),
            (
                "POST",
                &format!("{p}/merge_requests/4/approve"),
                201,
                json!({}),
            ),
            (
                "POST",
                &format!("{p}/merge_requests/4/notes"),
                201,
                json!({}),
            ),
            (
                "GET",
                &format!("{p}/repository/commits/abc/statuses"),
                200,
                json!([{"name": "t", "status": "success"}]),
            ),
        ]);
        let api = m.api(ForgeKind::Gitlab, "grp/sub", "app");
        assert_eq!(pull_requests(&api).await.unwrap()[0].number, 4);
        assert_eq!(ci_status(&api, "abc").await.unwrap().state, "success");

        let new = NewPullRequest {
            title: "Add x".into(),
            body: "b".into(),
            head: "feat".into(),
            base: "main".into(),
            draft: true,
        };
        create_pull_request(&api, &new).await.unwrap();
        submit_review(&api, 4, ReviewEvent::Approve, "")
            .await
            .unwrap();
        submit_review(&api, 4, ReviewEvent::RequestChanges, "fix it")
            .await
            .unwrap();
        assert!(submit_review(&api, 4, ReviewEvent::Comment, " ")
            .await
            .is_err());
        // Issues turned off: 404 → empty.
        assert!(issues(&api).await.unwrap().is_empty());

        let seen = m.requests();
        let create = seen
            .iter()
            .find(|r| r.method == "POST" && r.url.ends_with("/merge_requests"))
            .unwrap();
        assert_eq!(create.body["title"], "Draft: Add x");
        assert_eq!(create.body["source_branch"], "feat");
        assert!(seen.iter().any(|r| r.url.ends_with("/approve")));
        assert_eq!(seen.iter().filter(|r| r.url.ends_with("/notes")).count(), 1);
    }
}
