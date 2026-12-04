mod commands;
mod error;
mod git;
mod state;
#[cfg(test)]
mod test_support;
mod types;
mod watcher;

use state::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::open_repo,
            commands::clone_repo,
            commands::close_repo,
            commands::switch_repo,
            commands::get_open_repos,
            commands::get_commit_graph,
            commands::search_commits,
            commands::get_diff,
            commands::get_staged_diff,
            commands::get_file_diff,
            commands::apply_hunk_selection,
            commands::get_branches,
            commands::get_status,
            commands::git_action,
            commands::fetch_repo,
            commands::pull_repo,
            commands::check_push_status,
            commands::push_branch,
            commands::cancel_network_op,
            commands::list_remotes,
            commands::add_remote,
            commands::remove_remote,
            commands::rename_remote,
            commands::set_remote_url,
            commands::get_undo_state,
            commands::apply_undo_step,
            commands::get_file_history,
            commands::blame_file,
            commands::get_commit_file_diff,
            commands::github_repo,
            commands::github_pull_requests,
            commands::github_default_branch,
            commands::github_create_pull_request,
            commands::checkout_pull_request,
            commands::get_repo_state,
            commands::abort_merge,
            commands::continue_operation,
            commands::skip_operation,
            commands::abort_operation,
            commands::rebase_onto,
            commands::get_rebase_plan,
            commands::interactive_rebase,
            commands::get_conflict,
            commands::save_conflict_resolution,
            commands::resolve_conflict_with,
            commands::mark_conflict_resolved,
            commands::delete_branch,
            commands::rename_branch,
            commands::delete_remote_branch,
            commands::create_tag,
            commands::delete_tag,
            commands::delete_remote_tag,
            commands::amend_commit,
            commands::reset_to_commit,
            commands::stash_list,
            commands::stash_apply,
            commands::stash_drop,
            commands::merge_branch,
            commands::cherry_pick,
            commands::revert_commit,
            commands::watch_repo,
            commands::get_git_config,
            commands::set_git_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
