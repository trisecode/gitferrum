use crate::error::AppError;
use crate::git::graph::GraphFilter;
use crate::git::network::{Credentials, NetOptions, PullMode};
use crate::git::remote::RemoteInfo;
use crate::state::AppState;
use crate::types::{CommitGraph, DiffResult, RefLabel, RepoStatus};
use std::path::PathBuf;
use tauri::{Emitter, Runtime, State};

/// Options for a network command: its id (for cancel) and a sink that
/// forwards progress to the window as "network-progress" events.
fn net_options<R: Runtime>(
    app: &tauri::AppHandle<R>,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> NetOptions {
    let app = app.clone();
    NetOptions {
        op_id,
        credentials,
        on_progress: Some(Box::new(move |p| {
            let _ = app.emit("network-progress", &p);
        })),
        idle_timeout: None,
    }
}

#[tauri::command]
pub async fn open_repo(path: String, state: State<'_, AppState>) -> Result<RepoStatus, AppError> {
    let repo_path = PathBuf::from(&path);

    if !repo_path.exists() {
        return Err(AppError::PathNotFound(path));
    }

    // Verify it's a valid git repo
    crate::git::open_repo(&repo_path)?;

    state.add_repo(repo_path);

    crate::git::status::get_status(&PathBuf::from(&path))
}

#[tauri::command]
pub async fn close_repo(
    path: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, AppError> {
    let repo_path = PathBuf::from(&path);
    crate::git::graph::invalidate_cache(&repo_path);
    let new_active = state.remove_repo(&repo_path);
    Ok(new_active.map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn switch_repo(path: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.set_active_repo(PathBuf::from(&path))
}

#[tauri::command]
pub async fn get_open_repos(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    Ok(state
        .get_open_repos()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect())
}

#[tauri::command]
pub async fn clone_repo<R: Runtime>(
    app: tauri::AppHandle<R>,
    url: String,
    dest: String,
    op_id: Option<String>,
    credentials: Option<Credentials>,
    state: State<'_, AppState>,
) -> Result<RepoStatus, AppError> {
    let dest_path = PathBuf::from(&dest);
    let opts = net_options(&app, op_id, credentials);
    let target = dest_path.clone();
    blocking(move || crate::git::network::clone(&url, &target, opts)).await?;

    // Auto-open the cloned repo
    crate::git::open_repo(&dest_path)?;
    state.add_repo(dest_path);

    crate::git::status::get_status(&PathBuf::from(&dest))
}

/// A new repository, opened. `warning`: why it has no first commit, when
/// one was asked for and could not be made.
#[derive(serde::Serialize)]
pub struct InitResult {
    pub status: RepoStatus,
    pub warning: Option<String>,
}

#[tauri::command]
pub async fn init_repo(
    path: String,
    branch: String,
    readme: bool,
    state: State<'_, AppState>,
) -> Result<InitResult, AppError> {
    let dir = PathBuf::from(&path);
    let target = dir.clone();
    let warning = blocking(move || {
        crate::git::init::init(
            &target,
            &crate::git::init::InitOptions {
                branch: &branch,
                readme,
            },
        )
    })
    .await?;
    crate::git::open_repo(&dir)?;
    state.add_repo(dir.clone());
    Ok(InitResult {
        status: crate::git::status::get_status(&dir)?,
        warning,
    })
}

/// Add a line to `.gitignore`, and stop tracking `untrack`. Whether the
/// line was new.
#[tauri::command]
pub async fn ignore_paths(
    repo_path: String,
    pattern: String,
    untrack: Vec<String>,
) -> Result<bool, AppError> {
    blocking(move || crate::git::ignore::ignore(&PathBuf::from(&repo_path), &pattern, &untrack))
        .await
}

/// The interactive rebase in progress: how far, and the commit it stopped
/// at to be edited.
#[tauri::command]
pub async fn rebase_progress(
    repo_path: String,
) -> Result<Option<crate::git::operation::RebaseProgress>, AppError> {
    blocking(move || {
        Ok(crate::git::operation::rebase_progress(&PathBuf::from(
            repo_path,
        )))
    })
    .await
}

/// Whether merging `theirs` into `ours` would conflict, worked out in
/// memory. `None` when it cannot be told.
#[tauri::command]
pub async fn merge_forecast(
    repo_path: String,
    ours: String,
    theirs: String,
) -> Result<Option<crate::git::forecast::MergeForecast>, AppError> {
    blocking(move || crate::git::forecast::forecast(&PathBuf::from(repo_path), &ours, &theirs))
        .await
}

/// Everyone who wrote or co-wrote a commit, most frequent first.
#[tauri::command]
pub async fn repo_authors(repo_path: String) -> Result<Vec<crate::git::authors::Author>, AppError> {
    blocking(move || crate::git::authors::authors(&PathBuf::from(repo_path))).await
}

/// What fixing up `target` would mean (on this branch, pushed, merges after it).
#[tauri::command]
pub async fn fixup_info(
    repo_path: String,
    target: String,
) -> Result<crate::git::fixup::FixupInfo, AppError> {
    blocking(move || crate::git::fixup::info(&PathBuf::from(repo_path), &target)).await
}

/// Commit the staged changes as a fixup of `target`; with `apply`, fold it
/// in right away.
#[tauri::command]
pub async fn fixup_commit(
    repo_path: String,
    target: String,
    apply: bool,
) -> Result<crate::types::PullResult, AppError> {
    blocking(move || crate::git::fixup::fixup(&PathBuf::from(repo_path), &target, apply)).await
}

/// `fixup!` commits on the current branch waiting to be folded in.
#[tauri::command]
pub async fn pending_fixups(
    repo_path: String,
) -> Result<Vec<crate::git::fixup::PendingFixup>, AppError> {
    blocking(move || crate::git::fixup::pending(&PathBuf::from(repo_path))).await
}

/// Fold every pending fixup into its commit.
#[tauri::command]
pub async fn apply_fixups(repo_path: String) -> Result<crate::types::PullResult, AppError> {
    blocking(move || crate::git::fixup::autosquash(&PathBuf::from(repo_path))).await
}

/// Local branches merged into `base` or whose upstream is gone.
#[tauri::command]
pub async fn stale_branches(
    repo_path: String,
    base: String,
) -> Result<Vec<crate::git::cleanup::StaleBranch>, AppError> {
    blocking(move || crate::git::cleanup::stale(&PathBuf::from(repo_path), &base)).await
}

#[tauri::command]
pub async fn delete_branches(
    repo_path: String,
    branches: Vec<crate::git::cleanup::DeletedBranch>,
) -> Result<Vec<crate::git::cleanup::DeletedBranch>, AppError> {
    blocking(move || crate::git::cleanup::delete(&PathBuf::from(repo_path), &branches)).await
}

#[tauri::command]
pub async fn restore_branches(
    repo_path: String,
    branches: Vec<crate::git::cleanup::DeletedBranch>,
) -> Result<(), AppError> {
    blocking(move || crate::git::cleanup::restore(&PathBuf::from(repo_path), &branches)).await
}

/// Git Flow settings, or suggested ones while not set up.
#[tauri::command]
pub async fn flow_state(repo_path: String) -> Result<crate::git::flow::FlowState, AppError> {
    blocking(move || crate::git::flow::state(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn flow_init(
    repo_path: String,
    config: crate::git::flow::FlowConfig,
) -> Result<(), AppError> {
    blocking(move || crate::git::flow::init(&PathBuf::from(repo_path), &config)).await
}

#[tauri::command]
pub async fn flow_start(
    repo_path: String,
    kind: crate::git::flow::FlowKind,
    name: String,
) -> Result<String, AppError> {
    blocking(move || crate::git::flow::start(&PathBuf::from(repo_path), kind, &name)).await
}

#[tauri::command]
pub async fn flow_finish(
    repo_path: String,
    branch: String,
    tag_message: Option<String>,
    keep: bool,
) -> Result<crate::git::flow::FinishResult, AppError> {
    blocking(move || {
        crate::git::flow::finish(
            &PathBuf::from(repo_path),
            &branch,
            tag_message.as_deref(),
            keep,
        )
    })
    .await
}

#[tauri::command]
pub async fn get_commit_graph(
    repo_path: String,
    skip: usize,
    limit: usize,
    filter: Option<GraphFilter>,
) -> Result<CommitGraph, AppError> {
    // The first call walks the whole history: keep it off the async runtime.
    tokio::task::spawn_blocking(move || {
        crate::git::graph::build_filtered_graph(
            &PathBuf::from(&repo_path),
            skip,
            limit,
            &filter.unwrap_or_default(),
        )
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

/// Rows of the commit graph matching a query (see `graph::search`).
/// The first `rows` rows, or `None` when the layout is still `known_version`.
#[tauri::command]
pub async fn refresh_commit_graph(
    repo_path: String,
    rows: usize,
    filter: Option<GraphFilter>,
    known_version: Option<u64>,
) -> Result<Option<CommitGraph>, AppError> {
    blocking(move || {
        crate::git::graph::refresh_graph(
            &PathBuf::from(&repo_path),
            rows,
            &filter.unwrap_or_default(),
            known_version,
        )
    })
    .await
}

#[tauri::command]
pub async fn search_commits(
    repo_path: String,
    query: String,
    filter: Option<GraphFilter>,
) -> Result<Vec<u32>, AppError> {
    tokio::task::spawn_blocking(move || {
        crate::git::graph::search_filtered(
            &PathBuf::from(&repo_path),
            &query,
            &filter.unwrap_or_default(),
        )
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn get_diff(
    repo_path: String,
    from_hash: Option<String>,
    to_hash: Option<String>,
    ignore_whitespace: Option<bool>,
) -> Result<DiffResult, AppError> {
    crate::git::diff::get_diff(
        &PathBuf::from(&repo_path),
        from_hash.as_deref(),
        to_hash.as_deref(),
        ignore_whitespace.unwrap_or(false),
    )
}

#[tauri::command]
pub async fn get_file_diff(
    repo_path: String,
    path: String,
    old_path: Option<String>,
    kind: crate::git::diff::ChangeKind,
    ignore_whitespace: Option<bool>,
) -> Result<DiffResult, AppError> {
    crate::git::diff::get_file_diff_with(
        &PathBuf::from(&repo_path),
        &path,
        old_path.as_deref(),
        kind,
        ignore_whitespace.unwrap_or(false),
    )
}

/// Stage, unstage or discard one hunk, or only some of its lines.
#[tauri::command]
pub async fn apply_hunk_selection(
    repo_path: String,
    path: String,
    hunk_header: String,
    lines: Option<Vec<usize>>,
    action: crate::git::patch::PatchAction,
) -> Result<(), AppError> {
    crate::git::patch::apply_selection(
        &PathBuf::from(&repo_path),
        &path,
        &hunk_header,
        lines.as_deref(),
        action,
    )
}

#[tauri::command]
pub async fn get_staged_diff(repo_path: String) -> Result<DiffResult, AppError> {
    crate::git::diff::get_staged_diff(&PathBuf::from(&repo_path))
}

#[tauri::command]
pub async fn get_branches(repo_path: String) -> Result<Vec<RefLabel>, AppError> {
    crate::git::refs::list_refs(&PathBuf::from(&repo_path))
}

#[tauri::command]
pub async fn get_status(repo_path: String) -> Result<RepoStatus, AppError> {
    crate::git::status::get_status(&PathBuf::from(&repo_path))
}

#[tauri::command]
pub async fn check_push_status(repo_path: String) -> Result<crate::types::PushStatus, AppError> {
    blocking(move || crate::git::network::push_status(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn fetch_repo<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    remote: Option<String>,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    let opts = net_options(&app, op_id, credentials);
    blocking(move || crate::git::network::fetch(&PathBuf::from(repo_path), remote.as_deref(), opts))
        .await
}

#[tauri::command]
pub async fn pull_repo<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    mode: Option<PullMode>,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<PullResult, AppError> {
    let opts = net_options(&app, op_id, credentials);
    blocking(move || {
        crate::git::network::pull(&PathBuf::from(repo_path), mode.unwrap_or_default(), opts)
    })
    .await
}

#[tauri::command]
pub async fn get_repo_state(repo_path: String) -> Result<String, AppError> {
    Ok(crate::git::actions::get_repo_state(&PathBuf::from(
        &repo_path,
    )))
}

#[tauri::command]
pub async fn abort_merge(repo_path: String) -> Result<(), AppError> {
    crate::git::actions::abort_merge(&PathBuf::from(&repo_path))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn push_branch<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    remote: String,
    branch: String,
    set_upstream: bool,
    force: Option<bool>,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    let opts = net_options(&app, op_id, credentials);
    blocking(move || {
        crate::git::network::push(
            &PathBuf::from(repo_path),
            &remote,
            &branch,
            set_upstream,
            force.unwrap_or(false),
            opts,
        )
    })
    .await
}

#[tauri::command]
pub async fn cancel_network_op(op_id: String) -> Result<bool, AppError> {
    Ok(crate::git::network::cancel(&op_id))
}

// ─── v0.2.0: Branch/Tag CRUD, Reset, Amend, Stash, Merge, Cherry-pick, Revert ───

#[tauri::command]
pub async fn delete_branch(repo_path: String, name: String, force: bool) -> Result<(), AppError> {
    crate::git::actions::delete_branch(&PathBuf::from(&repo_path), &name, force)
}

#[tauri::command]
pub async fn rename_branch(
    repo_path: String,
    old_name: String,
    new_name: String,
) -> Result<(), AppError> {
    crate::git::actions::rename_branch(&PathBuf::from(&repo_path), &old_name, &new_name)
}

#[tauri::command]
pub async fn delete_remote_branch<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    remote: String,
    branch: String,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    let opts = net_options(&app, op_id, credentials);
    let refname = format!("refs/heads/{branch}");
    blocking(move || {
        crate::git::network::delete_remote_ref(&PathBuf::from(repo_path), &remote, &refname, opts)
    })
    .await
}

#[tauri::command]
pub async fn create_tag(
    repo_path: String,
    name: String,
    commit: String,
    message: Option<String>,
    sign: Option<bool>,
) -> Result<(), AppError> {
    // Signing may wait on gpg / ssh-agent: keep it off the async runtime.
    blocking(move || {
        crate::git::actions::create_tag(
            &PathBuf::from(&repo_path),
            &name,
            &commit,
            message.as_deref(),
            sign.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
pub async fn delete_tag(repo_path: String, name: String) -> Result<(), AppError> {
    crate::git::actions::delete_tag(&PathBuf::from(&repo_path), &name)
}

#[tauri::command]
pub async fn delete_remote_tag<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    remote: String,
    tag: String,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    let opts = net_options(&app, op_id, credentials);
    let refname = format!("refs/tags/{tag}");
    blocking(move || {
        crate::git::network::delete_remote_ref(&PathBuf::from(repo_path), &remote, &refname, opts)
    })
    .await
}

#[tauri::command]
pub async fn amend_commit(
    repo_path: String,
    message: String,
    sign: Option<bool>,
    no_verify: Option<bool>,
) -> Result<String, AppError> {
    blocking(move || {
        crate::git::actions::amend_commit(
            &PathBuf::from(&repo_path),
            &message,
            sign,
            no_verify.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
pub async fn reset_to_commit(
    repo_path: String,
    commit: String,
    mode: String,
) -> Result<(), AppError> {
    crate::git::actions::reset(&PathBuf::from(&repo_path), &commit, &mode)
}

#[tauri::command]
pub async fn stash_list(repo_path: String) -> Result<Vec<crate::git::stash::StashEntry>, AppError> {
    blocking(move || crate::git::stash::list(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn stash_save(
    repo_path: String,
    message: Option<String>,
    include_untracked: bool,
    paths: Vec<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::stash::save(
            &PathBuf::from(repo_path),
            &crate::git::stash::SaveOptions {
                message: message.as_deref(),
                include_untracked,
                paths: &paths,
            },
        )
    })
    .await
}

#[tauri::command]
pub async fn stash_show(
    repo_path: String,
    index: usize,
    oid: String,
    ignore_whitespace: Option<bool>,
) -> Result<DiffResult, AppError> {
    blocking(move || {
        crate::git::stash::show(
            &PathBuf::from(repo_path),
            index,
            &oid,
            ignore_whitespace.unwrap_or(false),
        )
    })
    .await
}

/// Apply, pop or drop one stash.
#[tauri::command]
pub async fn stash_action(
    repo_path: String,
    action: String,
    index: usize,
    oid: String,
) -> Result<(), AppError> {
    blocking(move || {
        let repo = PathBuf::from(repo_path);
        match action.as_str() {
            "apply" => crate::git::stash::apply(&repo, index, &oid),
            "pop" => crate::git::stash::pop(&repo, index, &oid),
            "drop" => crate::git::stash::drop(&repo, index, &oid),
            _ => Err(AppError::Other(format!("Unknown stash action '{action}'"))),
        }
    })
    .await
}

#[tauri::command]
pub async fn stash_branch(
    repo_path: String,
    index: usize,
    oid: String,
    name: String,
) -> Result<(), AppError> {
    blocking(move || crate::git::stash::branch(&PathBuf::from(repo_path), index, &oid, &name)).await
}

#[tauri::command]
pub async fn merge_branch(
    repo_path: String,
    branch: String,
) -> Result<crate::types::PullResult, AppError> {
    crate::git::actions::merge_branch(&PathBuf::from(&repo_path), &branch)
}

#[tauri::command]
pub async fn cherry_pick(
    repo_path: String,
    commits: Vec<String>,
) -> Result<crate::types::PullResult, AppError> {
    blocking(move || crate::git::actions::cherry_pick(&PathBuf::from(&repo_path), &commits)).await
}

#[tauri::command]
pub async fn revert_commit(
    repo_path: String,
    commits: Vec<String>,
) -> Result<crate::types::PullResult, AppError> {
    blocking(move || crate::git::actions::revert_commits(&PathBuf::from(&repo_path), &commits))
        .await
}

#[tauri::command]
pub async fn git_action(
    repo_path: String,
    action: String,
    args: serde_json::Value,
) -> Result<serde_json::Value, AppError> {
    let repo = PathBuf::from(&repo_path);

    match action.as_str() {
        "stage" => {
            let files: Vec<String> = serde_json::from_value(
                args.get("files")
                    .cloned()
                    .unwrap_or(serde_json::Value::Array(vec![])),
            )
            .map_err(|e| AppError::Other(e.to_string()))?;
            crate::git::actions::stage_files(&repo, &files)?;
            Ok(serde_json::json!({"success": true}))
        }
        "unstage" => {
            let files: Vec<String> = serde_json::from_value(
                args.get("files")
                    .cloned()
                    .unwrap_or(serde_json::Value::Array(vec![])),
            )
            .map_err(|e| AppError::Other(e.to_string()))?;
            crate::git::actions::unstage_files(&repo, &files)?;
            Ok(serde_json::json!({"success": true}))
        }
        "commit" => {
            let message = args
                .get("message")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing commit message".into()))?;
            let sign = args.get("sign").and_then(|v| v.as_bool());
            let no_verify = args
                .get("noVerify")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let hash = crate::git::actions::commit_with(&repo, message, sign, no_verify)?;
            Ok(serde_json::json!({"success": true, "hash": hash}))
        }
        "checkout" => {
            let branch = args
                .get("branch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing branch name".into()))?;
            crate::git::actions::checkout(&repo, branch)?;
            Ok(serde_json::json!({"success": true}))
        }
        "stash_push" => {
            let message = args.get("message").and_then(|v| v.as_str());
            crate::git::actions::stash_push(&repo, message)?;
            Ok(serde_json::json!({"success": true}))
        }
        "stash_pop" => {
            crate::git::actions::stash_pop(&repo)?;
            Ok(serde_json::json!({"success": true}))
        }
        "checkout_remote" => {
            let remote_branch = args
                .get("remoteBranch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing remote branch name".into()))?;
            crate::git::actions::checkout_remote_branch(&repo, remote_branch)?;
            Ok(serde_json::json!({"success": true}))
        }
        "checkout_detached" => {
            let ref_name = args
                .get("refName")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing ref name".into()))?;
            crate::git::actions::checkout_detached(&repo, ref_name)?;
            Ok(serde_json::json!({"success": true}))
        }
        "create_branch" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing branch name".into()))?;
            let start = args
                .get("startPoint")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let checkout = args
                .get("checkout")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            crate::git::actions::create_branch(&repo, name, start, checkout)?;
            Ok(serde_json::json!({"success": true}))
        }
        "fast_forward" => {
            let branch = args
                .get("branch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing branch".into()))?;
            let to = args
                .get("to")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing target".into()))?;
            crate::git::actions::fast_forward(&repo, branch, to)?;
            Ok(serde_json::json!({"success": true}))
        }
        "create_branch_from_remote" => {
            let new_name = args
                .get("newName")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing new branch name".into()))?;
            let remote_branch = args
                .get("remoteBranch")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Other("Missing remote branch name".into()))?;
            crate::git::actions::create_branch_from_remote(&repo, new_name, remote_branch)?;
            Ok(serde_json::json!({"success": true}))
        }
        "discard_files" => {
            let files: Vec<String> = serde_json::from_value(
                args.get("files")
                    .cloned()
                    .unwrap_or(serde_json::Value::Array(vec![])),
            )
            .map_err(|e| AppError::Other(e.to_string()))?;
            let untracked_files: Vec<String> = serde_json::from_value(
                args.get("untracked_files")
                    .cloned()
                    .unwrap_or(serde_json::Value::Array(vec![])),
            )
            .map_err(|e| AppError::Other(e.to_string()))?;
            crate::git::actions::discard_files(&repo, &files, &untracked_files)
        }
        "discard_all" => crate::git::actions::discard_all(&repo),
        _ => Err(AppError::Other(format!("Unknown action: {}", action))),
    }
}

// ─── Git global config (not repo-specific) ───

#[tauri::command]
pub async fn get_git_config() -> Result<serde_json::Value, AppError> {
    let (name, email) = crate::git::actions::get_git_config()?;
    Ok(serde_json::json!({"name": name, "email": email}))
}

#[tauri::command]
pub async fn set_git_config(name: String, email: String) -> Result<(), AppError> {
    crate::git::actions::set_git_config(&name, &email)
}

#[tauri::command]
pub async fn watch_repo<R: Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    repo_path: String,
) -> Result<(), AppError> {
    let path = PathBuf::from(&repo_path);
    let handle = crate::watcher::start_watcher(app, path.clone());
    state.set_watcher_handle(&path, handle);
    Ok(())
}

// ─── Operations in progress, rebase, conflicts ───

use crate::git::conflict::{ConflictFile, Side};
use crate::git::operation::{RebaseCommit, RebaseStep};
use crate::types::PullResult;

/// Run blocking git work off the async runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
}

#[tauri::command]
pub async fn continue_operation(repo_path: String) -> Result<PullResult, AppError> {
    blocking(move || crate::git::operation::continue_operation(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn skip_operation(repo_path: String) -> Result<PullResult, AppError> {
    blocking(move || crate::git::operation::skip_operation(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn abort_operation(repo_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::operation::abort_operation(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn rebase_onto(repo_path: String, upstream: String) -> Result<PullResult, AppError> {
    blocking(move || crate::git::operation::rebase_onto(&PathBuf::from(repo_path), &upstream)).await
}

#[tauri::command]
pub async fn get_rebase_plan(
    repo_path: String,
    base: String,
) -> Result<Vec<RebaseCommit>, AppError> {
    blocking(move || crate::git::operation::rebase_plan(&PathBuf::from(repo_path), &base)).await
}

#[tauri::command]
pub async fn interactive_rebase(
    repo_path: String,
    base: String,
    steps: Vec<RebaseStep>,
) -> Result<PullResult, AppError> {
    blocking(move || {
        crate::git::operation::interactive_rebase(&PathBuf::from(repo_path), &base, &steps)
    })
    .await
}

#[tauri::command]
pub async fn get_conflict(repo_path: String, path: String) -> Result<ConflictFile, AppError> {
    blocking(move || crate::git::conflict::get_conflict(&PathBuf::from(repo_path), &path)).await
}

#[tauri::command]
pub async fn save_conflict_resolution(
    repo_path: String,
    path: String,
    content: String,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::conflict::save_resolution(&PathBuf::from(repo_path), &path, &content)
    })
    .await
}

#[tauri::command]
pub async fn resolve_conflict_with(
    repo_path: String,
    path: String,
    side: Side,
) -> Result<(), AppError> {
    blocking(move || crate::git::conflict::resolve_with(&PathBuf::from(repo_path), &path, side))
        .await
}

#[tauri::command]
pub async fn mark_conflict_resolved(repo_path: String, path: String) -> Result<(), AppError> {
    blocking(move || crate::git::conflict::mark_resolved(&PathBuf::from(repo_path), &path)).await
}

// ─── Remotes ───

#[tauri::command]
pub async fn list_remotes(repo_path: String) -> Result<Vec<RemoteInfo>, AppError> {
    blocking(move || crate::git::remote::list_remotes(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn add_remote(repo_path: String, name: String, url: String) -> Result<(), AppError> {
    blocking(move || crate::git::remote::add_remote(&PathBuf::from(repo_path), &name, &url)).await
}

#[tauri::command]
pub async fn remove_remote(repo_path: String, name: String) -> Result<(), AppError> {
    blocking(move || crate::git::remote::remove_remote(&PathBuf::from(repo_path), &name)).await
}

#[tauri::command]
pub async fn rename_remote(
    repo_path: String,
    old_name: String,
    new_name: String,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::remote::rename_remote(&PathBuf::from(repo_path), &old_name, &new_name)
    })
    .await
}

#[tauri::command]
pub async fn set_remote_url(
    repo_path: String,
    name: String,
    fetch_url: String,
    push_url: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::remote::set_remote_url(
            &PathBuf::from(repo_path),
            &name,
            &fetch_url,
            push_url.as_deref(),
        )
    })
    .await
}

// ─── Undo / redo ───

use crate::git::undo::{UndoState, UndoStep};

#[tauri::command]
pub async fn get_undo_state(repo_path: String) -> Result<UndoState, AppError> {
    blocking(move || Ok(crate::git::undo::undo_state(&PathBuf::from(repo_path)))).await
}

/// Run an undo or redo step; returns the step that reverses it.
#[tauri::command]
pub async fn apply_undo_step(repo_path: String, step: UndoStep) -> Result<UndoStep, AppError> {
    blocking(move || crate::git::undo::apply(&PathBuf::from(repo_path), &step)).await
}

// ─── File history and blame ───

use crate::git::history::{BlameResult, FileCommit};

#[tauri::command]
pub async fn get_file_history(
    repo_path: String,
    path: String,
    limit: Option<usize>,
) -> Result<Vec<FileCommit>, AppError> {
    blocking(move || {
        crate::git::history::file_history(&PathBuf::from(repo_path), &path, limit.unwrap_or(500))
    })
    .await
}

#[tauri::command]
pub async fn blame_file(
    repo_path: String,
    path: String,
    rev: Option<String>,
) -> Result<BlameResult, AppError> {
    blocking(move || crate::git::history::blame(&PathBuf::from(repo_path), &path, rev.as_deref()))
        .await
}

#[tauri::command]
pub async fn compare_refs(
    repo_path: String,
    from: String,
    to: String,
    since_base: bool,
    ignore_whitespace: Option<bool>,
) -> Result<crate::git::diff::CompareResult, AppError> {
    blocking(move || {
        crate::git::diff::compare(
            &PathBuf::from(repo_path),
            &from,
            &to,
            since_base,
            ignore_whitespace.unwrap_or(false),
        )
    })
    .await
}

#[tauri::command]
pub async fn get_commit_file_diff(
    repo_path: String,
    commit: String,
    path: String,
    old_path: Option<String>,
    ignore_whitespace: Option<bool>,
) -> Result<DiffResult, AppError> {
    blocking(move || {
        crate::git::diff::get_commit_file_diff(
            &PathBuf::from(repo_path),
            &commit,
            &path,
            old_path.as_deref(),
            ignore_whitespace.unwrap_or(false),
        )
    })
    .await
}

// ─── Hosting services (GitHub, GitLab, Bitbucket) ───

use crate::git::forge::{
    CiStatus, ForgeRepo, Issue, NewPullRequest, PrDetail, PullRequest, ReviewEvent,
};

#[tauri::command]
pub async fn forge_repo(repo_path: String) -> Result<Option<ForgeRepo>, AppError> {
    blocking(move || Ok(crate::git::forge::detect(&PathBuf::from(repo_path)))).await
}

#[tauri::command]
pub async fn forge_pull_requests(
    repo_path: String,
    credentials: Option<Credentials>,
) -> Result<Vec<PullRequest>, AppError> {
    crate::git::forge::pull_requests(&PathBuf::from(repo_path), credentials).await
}

#[tauri::command]
pub async fn forge_default_branch(
    repo_path: String,
    credentials: Option<Credentials>,
) -> Result<String, AppError> {
    crate::git::forge::default_branch(&PathBuf::from(repo_path), credentials).await
}

#[tauri::command]
pub async fn forge_create_pull_request(
    repo_path: String,
    pull_request: NewPullRequest,
    credentials: Option<Credentials>,
) -> Result<PullRequest, AppError> {
    crate::git::forge::create_pull_request(&PathBuf::from(repo_path), pull_request, credentials)
        .await
}

#[tauri::command]
pub async fn forge_ci_statuses(
    repo_path: String,
    shas: Vec<String>,
    credentials: Option<Credentials>,
) -> Result<std::collections::HashMap<String, CiStatus>, AppError> {
    crate::git::forge::ci_statuses(&PathBuf::from(repo_path), shas, credentials).await
}

#[tauri::command]
pub async fn forge_pull_request_detail(
    repo_path: String,
    number: u64,
    credentials: Option<Credentials>,
) -> Result<PrDetail, AppError> {
    crate::git::forge::pull_request_detail(&PathBuf::from(repo_path), number, credentials).await
}

#[tauri::command]
pub async fn forge_submit_review(
    repo_path: String,
    number: u64,
    event: ReviewEvent,
    body: String,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    crate::git::forge::submit_review(&PathBuf::from(repo_path), number, event, body, credentials)
        .await
}

#[tauri::command]
pub async fn forge_add_comment(
    repo_path: String,
    number: u64,
    body: String,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    crate::git::forge::add_comment(&PathBuf::from(repo_path), number, body, credentials).await
}

#[tauri::command]
pub async fn forge_issues(
    repo_path: String,
    credentials: Option<Credentials>,
) -> Result<Vec<Issue>, AppError> {
    crate::git::forge::issues(&PathBuf::from(repo_path), credentials).await
}

/// The signed-in user's login on the repository's hosting service.
#[tauri::command]
pub async fn forge_viewer(
    repo_path: String,
    credentials: Option<Credentials>,
) -> Result<String, AppError> {
    crate::git::forge::viewer(&PathBuf::from(repo_path), credentials).await
}

/// The SSH keys in ~/.ssh.
#[tauri::command]
pub async fn ssh_keys_list() -> Result<Vec<crate::git::sshkeys::SshKey>, AppError> {
    blocking(|| crate::git::sshkeys::list(&crate::git::sshkeys::ssh_dir())).await
}

/// Make a new key pair in ~/.ssh.
#[tauri::command]
pub async fn ssh_key_generate(
    key: crate::git::sshkeys::NewSshKey,
) -> Result<crate::git::sshkeys::SshKey, AppError> {
    blocking(move || crate::git::sshkeys::generate(&crate::git::sshkeys::ssh_dir(), &key)).await
}

/// Try a key against a service (`ssh -T git@host`).
#[tauri::command]
pub async fn ssh_key_test(
    host: String,
    path: String,
) -> Result<crate::git::sshkeys::SshTest, AppError> {
    blocking(move || crate::git::sshkeys::test(&host, &PathBuf::from(path))).await
}

/// Add a public key to the signed-in account on a service.
#[tauri::command]
pub async fn ssh_key_upload(
    host: String,
    title: String,
    public_key: String,
    credentials: Option<Credentials>,
) -> Result<(), AppError> {
    crate::git::forge::add_ssh_key(&host, &title, &public_key, credentials).await
}

/// Check a Jira / Linear / Azure DevOps token and keep it in the keychain.
#[tauri::command]
pub async fn tracker_connect(
    account: crate::trackers::TrackerAccount,
    token: String,
) -> Result<serde_json::Value, AppError> {
    let (account, name) = crate::trackers::connect(account, token).await?;
    Ok(serde_json::json!({ "account": account, "name": name }))
}

#[tauri::command]
pub async fn tracker_disconnect(account: crate::trackers::TrackerAccount) -> Result<(), AppError> {
    blocking(move || {
        crate::trackers::disconnect(account);
        Ok(())
    })
    .await
}

/// Open issues assigned to the user on a connected tracker.
#[tauri::command]
pub async fn tracker_issues(
    account: crate::trackers::TrackerAccount,
) -> Result<Vec<crate::trackers::TrackerIssue>, AppError> {
    crate::trackers::issues(account).await
}

/// Branch, sync and changes of a repository, for the workspace overview.
#[tauri::command]
pub async fn repo_summary(repo_path: String) -> Result<crate::git::summary::RepoSummary, AppError> {
    blocking(move || crate::git::summary::summary(&PathBuf::from(repo_path))).await
}

#[tauri::command]
pub async fn checkout_pull_request<R: Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    pull_request: PullRequest,
    op_id: Option<String>,
    credentials: Option<Credentials>,
) -> Result<String, AppError> {
    let opts = net_options(&app, op_id, credentials);
    blocking(move || {
        crate::git::forge::checkout_pull_request(&PathBuf::from(repo_path), &pull_request, opts)
    })
    .await
}

// ─── Identity, profiles, signatures ───

use crate::git::identity::{Identity, Profile, SignatureInfo};

/// Identity in effect for a repository, or the global one without a path.
#[tauri::command]
pub async fn get_identity(repo_path: Option<String>) -> Result<Identity, AppError> {
    blocking(move || {
        Ok(crate::git::identity::identity(
            repo_path.as_deref().map(std::path::Path::new),
        ))
    })
    .await
}

/// Write a profile into a repository's config, or globally without a path.
#[tauri::command]
pub async fn apply_profile(repo_path: Option<String>, profile: Profile) -> Result<(), AppError> {
    blocking(move || {
        crate::git::identity::apply_profile(
            repo_path.as_deref().map(std::path::Path::new),
            &profile,
        )
    })
    .await
}

#[tauri::command]
pub async fn clear_profile(repo_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::identity::clear_profile(&PathBuf::from(&repo_path))).await
}

#[tauri::command]
pub async fn verify_commit(repo_path: String, oid: String) -> Result<SignatureInfo, AppError> {
    blocking(move || crate::git::identity::verify_commit(&PathBuf::from(&repo_path), &oid)).await
}

// ─── Worktrees, submodules, LFS, bisect, reflog ───

fn path(repo_path: &str) -> PathBuf {
    PathBuf::from(repo_path)
}

#[tauri::command]
pub async fn list_worktrees(
    repo_path: String,
) -> Result<Vec<crate::git::worktree::Worktree>, AppError> {
    blocking(move || crate::git::worktree::list(&path(&repo_path))).await
}

#[tauri::command]
pub async fn add_worktree(
    repo_path: String,
    worktree_path: String,
    new_branch: Option<String>,
    start: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::worktree::add(
            &path(&repo_path),
            &worktree_path,
            new_branch.as_deref(),
            start.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn remove_worktree(
    repo_path: String,
    worktree_path: String,
    force: bool,
) -> Result<(), AppError> {
    blocking(move || crate::git::worktree::remove(&path(&repo_path), &worktree_path, force)).await
}

#[tauri::command]
pub async fn prune_worktrees(repo_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::worktree::prune(&path(&repo_path))).await
}

#[tauri::command]
pub async fn lock_worktree(
    repo_path: String,
    worktree_path: String,
    locked: bool,
) -> Result<(), AppError> {
    blocking(move || crate::git::worktree::set_locked(&path(&repo_path), &worktree_path, locked))
        .await
}

#[tauri::command]
pub async fn list_submodules(
    repo_path: String,
) -> Result<Vec<crate::git::submodule::Submodule>, AppError> {
    blocking(move || crate::git::submodule::list(&path(&repo_path))).await
}

#[tauri::command]
pub async fn update_submodules(repo_path: String, paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || crate::git::submodule::update(&path(&repo_path), &paths)).await
}

#[tauri::command]
pub async fn sync_submodules(repo_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::submodule::sync(&path(&repo_path))).await
}

#[tauri::command]
pub async fn add_submodule(
    repo_path: String,
    url: String,
    sub_path: String,
    branch: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::submodule::add(&path(&repo_path), &url, &sub_path, branch.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn remove_submodule(repo_path: String, sub_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::submodule::remove(&path(&repo_path), &sub_path)).await
}

#[tauri::command]
pub async fn lfs_status(repo_path: String) -> Result<crate::git::lfs::LfsStatus, AppError> {
    blocking(move || crate::git::lfs::status(&path(&repo_path))).await
}

/// install | track | untrack | pull
#[tauri::command]
pub async fn lfs_action(
    repo_path: String,
    action: String,
    pattern: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        let r = path(&repo_path);
        let pattern = pattern.unwrap_or_default();
        match action.as_str() {
            "install" => crate::git::lfs::install(&r),
            "track" => crate::git::lfs::track(&r, &pattern),
            "untrack" => crate::git::lfs::untrack(&r, &pattern),
            "pull" => crate::git::lfs::pull(&r),
            other => Err(AppError::Other(format!("Unknown LFS action: {other}"))),
        }
    })
    .await
}

#[tauri::command]
pub async fn bisect_state(repo_path: String) -> Result<crate::git::bisect::BisectState, AppError> {
    blocking(move || crate::git::bisect::state(&path(&repo_path))).await
}

#[tauri::command]
pub async fn bisect_start(
    repo_path: String,
    bad: Option<String>,
    good: Vec<String>,
) -> Result<crate::git::bisect::BisectState, AppError> {
    blocking(move || crate::git::bisect::start(&path(&repo_path), bad.as_deref(), &good)).await
}

#[tauri::command]
pub async fn bisect_mark(
    repo_path: String,
    term: String,
    rev: Option<String>,
) -> Result<crate::git::bisect::BisectState, AppError> {
    blocking(move || crate::git::bisect::mark(&path(&repo_path), &term, rev.as_deref())).await
}

#[tauri::command]
pub async fn bisect_reset(repo_path: String) -> Result<(), AppError> {
    blocking(move || crate::git::bisect::reset(&path(&repo_path))).await
}

#[tauri::command]
pub async fn get_reflog(
    repo_path: String,
    refname: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<crate::git::reflog::ReflogEntry>, AppError> {
    blocking(move || {
        crate::git::reflog::reflog(&path(&repo_path), refname.as_deref(), limit.unwrap_or(500))
    })
    .await
}

// ─── Image diff, external tools, terminal ───

/// A file's bytes as base64 (working tree when `rev` is None, the index
/// when it is ""), or None when the file is not there.
#[tauri::command]
pub async fn read_file_bytes(
    repo_path: String,
    rev: Option<String>,
    path: String,
) -> Result<Option<String>, AppError> {
    use base64::Engine;
    blocking(move || {
        let bytes =
            crate::git::tools::read_file_bytes(&PathBuf::from(repo_path), rev.as_deref(), &path)?;
        Ok(bytes.map(|b| base64::engine::general_purpose::STANDARD.encode(b)))
    })
    .await
}

#[tauri::command]
pub async fn open_difftool(
    repo_path: String,
    target: crate::git::tools::DiffTarget,
    path: String,
    old_path: Option<String>,
    tool: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::tools::open_difftool(
            &PathBuf::from(repo_path),
            &target,
            &path,
            old_path.as_deref(),
            tool.as_deref(),
        )
    })
    .await
}

/// Runs until the merge tool is closed; true when the file is resolved.
#[tauri::command]
pub async fn run_mergetool(
    repo_path: String,
    path: String,
    tool: Option<String>,
) -> Result<bool, AppError> {
    blocking(move || {
        crate::git::tools::run_mergetool(&PathBuf::from(repo_path), &path, tool.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn open_external_terminal(path: String, app: Option<String>) -> Result<(), AppError> {
    blocking(move || {
        crate::git::tools::open_external_terminal(&PathBuf::from(path), app.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn open_in_editor(
    repo_path: String,
    path: String,
    editor: Option<String>,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::tools::open_in_editor(&PathBuf::from(repo_path), &path, editor.as_deref())
    })
    .await
}

/// Show a file ("" for the repository) in Finder / Explorer / the file manager.
#[tauri::command]
pub async fn reveal_path(repo_path: String, path: String) -> Result<(), AppError> {
    blocking(move || crate::git::tools::reveal(&PathBuf::from(repo_path), &path)).await
}

#[tauri::command]
pub async fn terminal_open<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    terminals: tauri::State<'_, crate::terminal::Terminals>,
    cwd: String,
    cols: u16,
    rows: u16,
    shell: Option<String>,
) -> Result<u32, AppError> {
    terminals.open(app, &PathBuf::from(cwd), cols, rows, shell.as_deref())
}

#[tauri::command]
pub async fn terminal_write(
    terminals: tauri::State<'_, crate::terminal::Terminals>,
    id: u32,
    data: String,
) -> Result<(), AppError> {
    terminals.write(id, &data)
}

#[tauri::command]
pub async fn terminal_resize(
    terminals: tauri::State<'_, crate::terminal::Terminals>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), AppError> {
    terminals.resize(id, cols, rows)
}

#[tauri::command]
pub async fn terminal_close(
    terminals: tauri::State<'_, crate::terminal::Terminals>,
    id: u32,
) -> Result<(), AppError> {
    terminals.close(id);
    Ok(())
}

// ─── AI ───

use crate::ai::{KeySlot, Provider};

#[tauri::command]
pub async fn ai_key_status(slot: KeySlot) -> Result<crate::ai::KeyStatus, AppError> {
    blocking(move || Ok(crate::ai::key_status(&slot))).await
}

#[tauri::command]
pub async fn ai_set_key(slot: KeySlot, key: String) -> Result<(), AppError> {
    blocking(move || crate::ai::set_key(&slot, &key)).await
}

#[tauri::command]
pub async fn ai_clear_key(slot: KeySlot) -> Result<(), AppError> {
    blocking(move || crate::ai::clear_key(&slot)).await
}

/// Installed assistant CLIs (`paths`: custom locations by binary name).
#[tauri::command]
pub async fn ai_detect_clis(
    paths: Option<std::collections::HashMap<String, String>>,
) -> Result<Vec<crate::ai::cli::CliInfo>, AppError> {
    Ok(crate::ai::cli::detect(&paths.unwrap_or_default()).await)
}

#[tauri::command]
pub async fn ai_list_models(id: String, base_url: String) -> Result<Vec<String>, AppError> {
    crate::ai::list_models(&id, &base_url).await
}

/// A commit message for the staged changes; the text also streams as
/// "ai-delta" events under `request_id`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands take their arguments flat.
pub async fn ai_commit_message<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    request_id: String,
    provider: Provider,
    hint: Option<String>,
    paths: Option<Vec<String>>,
    language: Option<String>,
    allow_large: Option<bool>,
) -> Result<String, AppError> {
    let task = blocking(move || {
        let paths = paths.unwrap_or_default();
        crate::ai::commit_task(
            &PathBuf::from(repo_path),
            &crate::ai::CommitOptions {
                hint: hint.as_deref(),
                paths: &paths,
                language: language.as_deref(),
                allow_large: allow_large.unwrap_or(false),
            },
        )
    })
    .await?;
    let text = crate::ai::run(&app, &request_id, &provider, task).await?;
    Ok(crate::ai::clean_message(&text))
}

#[tauri::command]
pub async fn ai_explain_commit<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    oid: String,
    request_id: String,
    provider: Provider,
    locale: Option<String>,
    allow_large: Option<bool>,
) -> Result<String, AppError> {
    let task = blocking(move || {
        crate::ai::explain_task(
            &PathBuf::from(repo_path),
            &oid,
            locale.as_deref(),
            allow_large.unwrap_or(false),
        )
    })
    .await?;
    crate::ai::run(&app, &request_id, &provider, task).await
}

/// One message for commits squashed together (`oids` in rebase order).
#[tauri::command]
pub async fn ai_squash_message<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    request_id: String,
    provider: Provider,
    oids: Vec<String>,
    language: Option<String>,
    allow_large: Option<bool>,
) -> Result<String, AppError> {
    let task = blocking(move || {
        crate::ai::squash::task(
            &PathBuf::from(repo_path),
            &oids,
            language.as_deref(),
            allow_large.unwrap_or(false),
        )
    })
    .await?;
    let text = crate::ai::run(&app, &request_id, &provider, task).await?;
    Ok(crate::ai::clean_message(&text))
}

/// A review of what the next commit holds (staged plus `paths`), without staging.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands take their arguments flat.
pub async fn ai_review_changes<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    request_id: String,
    provider: Provider,
    paths: Option<Vec<String>>,
    locale: Option<String>,
    allow_large: Option<bool>,
) -> Result<Vec<crate::ai::review::Finding>, AppError> {
    let task = blocking(move || {
        crate::ai::review::task(
            &PathBuf::from(repo_path),
            &paths.unwrap_or_default(),
            locale.as_deref(),
            allow_large.unwrap_or(false),
        )
    })
    .await?;
    let text = crate::ai::run(&app, &request_id, &provider, task).await?;
    crate::ai::review::parse(&text)
}

/// A pull request title and description for the current branch against `base`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands take their arguments flat.
pub async fn ai_pull_request<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    remote: String,
    base: String,
    request_id: String,
    provider: Provider,
    hint: Option<String>,
    language: Option<String>,
    allow_large: Option<bool>,
) -> Result<String, AppError> {
    let task = blocking(move || {
        crate::ai::pr::task(
            &PathBuf::from(repo_path),
            &crate::ai::pr::PrOptions {
                remote: &remote,
                base: &base,
                hint: hint.as_deref(),
                language: language.as_deref(),
                allow_large: allow_large.unwrap_or(false),
            },
        )
    })
    .await?;
    let text = crate::ai::run(&app, &request_id, &provider, task).await?;
    Ok(crate::ai::clean_message(&text))
}

/// Proposals for conflict blocks of `path` (indices from 0); nothing is written.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // Tauri commands take their arguments flat.
pub async fn ai_resolve_conflict<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    repo_path: String,
    path: String,
    blocks: Vec<usize>,
    request_id: String,
    provider: Provider,
    locale: Option<String>,
    allow_large: Option<bool>,
) -> Result<Vec<crate::ai::conflict::BlockProposal>, AppError> {
    let asked = blocks.clone();
    let task = blocking(move || {
        crate::ai::conflict::task(
            &PathBuf::from(repo_path),
            &path,
            &blocks,
            locale.as_deref(),
            allow_large.unwrap_or(false),
        )
    })
    .await?;
    let text = crate::ai::run(&app, &request_id, &provider, task).await?;
    crate::ai::conflict::parse(&text, &asked)
}

/// Send a tiny request to check a provider is set up.
#[tauri::command]
pub async fn ai_test<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    request_id: String,
    provider: Provider,
) -> Result<String, AppError> {
    crate::ai::run(&app, &request_id, &provider, crate::ai::test_task()).await
}

#[tauri::command]
pub async fn ai_cancel(request_id: String) -> Result<(), AppError> {
    crate::ai::cancel(&request_id);
    Ok(())
}

// ─── Patch files ───

/// The commits as one patch (oldest first), e.g. to copy.
#[tauri::command]
pub async fn format_patches(repo_path: String, oids: Vec<String>) -> Result<String, AppError> {
    blocking(move || crate::git::patches::format(&PathBuf::from(repo_path), &oids)).await
}

#[tauri::command]
pub async fn save_patches(
    repo_path: String,
    oids: Vec<String>,
    dest: String,
) -> Result<(), AppError> {
    blocking(move || {
        crate::git::patches::save(&PathBuf::from(repo_path), &oids, &PathBuf::from(dest))
    })
    .await
}

#[tauri::command]
pub async fn inspect_patch(
    repo_path: String,
    path: Option<String>,
    text: Option<String>,
) -> Result<crate::git::patches::PatchInfo, AppError> {
    blocking(move || {
        let patch = crate::git::patches::read_source(path.as_deref(), text.as_deref())?;
        crate::git::patches::inspect(&PathBuf::from(repo_path), &patch)
    })
    .await
}

#[tauri::command]
pub async fn apply_patch(
    repo_path: String,
    path: Option<String>,
    text: Option<String>,
    as_commits: bool,
) -> Result<(), AppError> {
    blocking(move || {
        let patch = crate::git::patches::read_source(path.as_deref(), text.as_deref())?;
        crate::git::patches::apply(&PathBuf::from(repo_path), &patch, as_commits)
    })
    .await
}

// ─── In-app editor ───

#[tauri::command]
pub async fn read_work_file(
    repo_path: String,
    path: String,
) -> Result<crate::git::workfile::WorkFile, AppError> {
    blocking(move || crate::git::workfile::read(&PathBuf::from(repo_path), &path)).await
}

#[tauri::command]
pub async fn write_work_file(
    repo_path: String,
    path: String,
    content: String,
    expected: Option<String>,
) -> Result<String, AppError> {
    blocking(move || {
        crate::git::workfile::write(
            &PathBuf::from(repo_path),
            &path,
            &content,
            expected.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn list_work_files(repo_path: String) -> Result<Vec<String>, AppError> {
    blocking(move || crate::git::workfile::list(&PathBuf::from(repo_path))).await
}
