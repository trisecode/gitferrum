mod ai;
mod commands;
#[cfg(feature = "e2e")]
pub mod e2e;
mod error;
mod git;
mod state;
mod terminal;
#[cfg(test)]
mod test_support;
mod trackers;
mod types;
mod watcher;

use state::AppState;

/// Every command the frontend can call. A macro so the e2e bridge can
/// register the same list on its mock runtime.
macro_rules! app_commands {
    () => {
        tauri::generate_handler![
            crate::commands::open_repo,
            crate::commands::clone_repo,
            crate::commands::init_repo,
            crate::commands::ignore_paths,
            crate::commands::rebase_progress,
            crate::commands::merge_forecast,
            crate::commands::repo_authors,
            crate::commands::fixup_info,
            crate::commands::fixup_commit,
            crate::commands::pending_fixups,
            crate::commands::apply_fixups,
            crate::commands::stale_branches,
            crate::commands::flow_state,
            crate::commands::forge_viewer,
            crate::commands::repo_summary,
            crate::commands::ssh_keys_list,
            crate::commands::ssh_key_generate,
            crate::commands::ssh_key_test,
            crate::commands::ssh_key_upload,
            crate::commands::tracker_connect,
            crate::commands::tracker_disconnect,
            crate::commands::tracker_issues,
            crate::commands::flow_init,
            crate::commands::flow_start,
            crate::commands::flow_finish,
            crate::commands::delete_branches,
            crate::commands::restore_branches,
            crate::commands::close_repo,
            crate::commands::switch_repo,
            crate::commands::get_open_repos,
            crate::commands::get_commit_graph,
            crate::commands::search_commits,
            crate::commands::refresh_commit_graph,
            crate::commands::get_diff,
            crate::commands::get_staged_diff,
            crate::commands::get_file_diff,
            crate::commands::apply_hunk_selection,
            crate::commands::get_branches,
            crate::commands::get_status,
            crate::commands::git_action,
            crate::commands::fetch_repo,
            crate::commands::pull_repo,
            crate::commands::check_push_status,
            crate::commands::push_branch,
            crate::commands::cancel_network_op,
            crate::commands::list_remotes,
            crate::commands::add_remote,
            crate::commands::remove_remote,
            crate::commands::rename_remote,
            crate::commands::set_remote_url,
            crate::commands::get_undo_state,
            crate::commands::apply_undo_step,
            crate::commands::get_file_history,
            crate::commands::blame_file,
            crate::commands::get_commit_file_diff,
            crate::commands::compare_refs,
            crate::commands::format_patches,
            crate::commands::save_patches,
            crate::commands::inspect_patch,
            crate::commands::apply_patch,
            crate::commands::forge_repo,
            crate::commands::forge_pull_requests,
            crate::commands::forge_default_branch,
            crate::commands::forge_create_pull_request,
            crate::commands::forge_ci_statuses,
            crate::commands::forge_pull_request_detail,
            crate::commands::forge_submit_review,
            crate::commands::forge_add_comment,
            crate::commands::forge_issues,
            crate::commands::checkout_pull_request,
            crate::commands::get_repo_state,
            crate::commands::abort_merge,
            crate::commands::continue_operation,
            crate::commands::skip_operation,
            crate::commands::abort_operation,
            crate::commands::rebase_onto,
            crate::commands::get_rebase_plan,
            crate::commands::interactive_rebase,
            crate::commands::get_conflict,
            crate::commands::save_conflict_resolution,
            crate::commands::resolve_conflict_with,
            crate::commands::mark_conflict_resolved,
            crate::commands::delete_branch,
            crate::commands::rename_branch,
            crate::commands::delete_remote_branch,
            crate::commands::create_tag,
            crate::commands::delete_tag,
            crate::commands::delete_remote_tag,
            crate::commands::amend_commit,
            crate::commands::read_work_file,
            crate::commands::write_work_file,
            crate::commands::list_work_files,
            crate::commands::reset_to_commit,
            crate::commands::stash_list,
            crate::commands::stash_save,
            crate::commands::stash_show,
            crate::commands::stash_action,
            crate::commands::stash_branch,
            crate::commands::merge_branch,
            crate::commands::cherry_pick,
            crate::commands::revert_commit,
            crate::commands::watch_repo,
            crate::commands::get_git_config,
            crate::commands::set_git_config,
            crate::commands::get_identity,
            crate::commands::apply_profile,
            crate::commands::clear_profile,
            crate::commands::verify_commit,
            crate::commands::list_worktrees,
            crate::commands::add_worktree,
            crate::commands::remove_worktree,
            crate::commands::prune_worktrees,
            crate::commands::lock_worktree,
            crate::commands::list_submodules,
            crate::commands::update_submodules,
            crate::commands::sync_submodules,
            crate::commands::add_submodule,
            crate::commands::remove_submodule,
            crate::commands::lfs_status,
            crate::commands::lfs_action,
            crate::commands::bisect_state,
            crate::commands::bisect_start,
            crate::commands::bisect_mark,
            crate::commands::bisect_reset,
            crate::commands::get_reflog,
            crate::commands::read_file_bytes,
            crate::commands::open_difftool,
            crate::commands::run_mergetool,
            crate::commands::open_external_terminal,
            crate::commands::open_in_editor,
            crate::commands::reveal_path,
            crate::commands::terminal_open,
            crate::commands::terminal_write,
            crate::commands::terminal_resize,
            crate::commands::terminal_close,
            crate::commands::ai_key_status,
            crate::commands::ai_set_key,
            crate::commands::ai_clear_key,
            crate::commands::ai_detect_clis,
            crate::commands::ai_list_models,
            crate::commands::ai_commit_message,
            crate::commands::ai_explain_commit,
            crate::commands::ai_resolve_conflict,
            crate::commands::ai_pull_request,
            crate::commands::ai_review_changes,
            crate::commands::ai_squash_message,
            crate::commands::ai_test,
            crate::commands::ai_cancel,
        ]
    };
}
#[cfg(feature = "e2e")]
pub(crate) use app_commands;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::new())
        .manage(terminal::Terminals::default())
        .invoke_handler(app_commands!())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
