use crate::error::AppError;
use std::path::Path;
use std::process::Command;

/// Create a local branch tracking a remote branch and check it out.
/// e.g. remote_branch = "origin/feature" → creates local "feature" and checks it out.
pub fn checkout_remote_branch(repo_path: &Path, remote_branch: &str) -> Result<(), AppError> {
    let lock_file = repo_path.join(".git/index.lock");
    if lock_file.exists() {
        let _ = std::fs::remove_file(&lock_file);
    }

    // Extract local name: "origin/feature" → "feature"
    let local_name = remote_branch
        .split('/')
        .skip(1)
        .collect::<Vec<_>>()
        .join("/");

    if local_name.is_empty() || local_name.starts_with('-') {
        return Err(AppError::Other(format!(
            "Invalid remote branch: {}",
            remote_branch
        )));
    }

    // A local branch of that name already: check it out instead. Asked
    // up front, not read from git's error, which is in the user's language.
    let exists = Command::new("git")
        .current_dir(repo_path)
        .args([
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{local_name}"),
        ])
        .output()?
        .status
        .success();
    let tracking = format!("refs/remotes/{}", remote_branch);
    let args: Vec<&str> = if exists {
        vec!["checkout", &local_name]
    } else {
        vec!["checkout", "-b", &local_name, "--track", &tracking]
    };
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(&args)
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Checkout a remote branch in detached HEAD mode (browse without creating a local branch).
pub fn checkout_detached(repo_path: &Path, ref_name: &str) -> Result<(), AppError> {
    let lock_file = repo_path.join(".git/index.lock");
    if lock_file.exists() {
        let _ = std::fs::remove_file(&lock_file);
    }

    let output = Command::new("git")
        .current_dir(repo_path)
        .args([
            "checkout",
            "--detach",
            &format!("refs/remotes/{}", ref_name),
        ])
        .output()?;

    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    Ok(())
}

/// Create a new local branch from a remote branch with a custom name.
pub fn create_branch_from_remote(
    repo_path: &Path,
    new_name: &str,
    remote_branch: &str,
) -> Result<(), AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args([
            "checkout",
            "-b",
            new_name,
            "--track",
            &format!("refs/remotes/{}", remote_branch),
        ])
        .output()?;

    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    Ok(())
}

/// Create branch `name` at `start_point` (HEAD when empty), optionally
/// checking it out. The name is validated by git itself.
pub fn create_branch(
    repo_path: &Path,
    name: &str,
    start_point: &str,
    checkout: bool,
) -> Result<(), AppError> {
    let name = name.trim();
    if name.is_empty() || name.starts_with('-') {
        return Err(AppError::Other(format!("Invalid branch name: {name}")));
    }
    let valid = Command::new("git")
        .current_dir(repo_path)
        .args(["check-ref-format", "--branch", name])
        .output()?;
    if !valid.status.success() {
        return Err(AppError::Other(format!("Invalid branch name: {name}")));
    }
    let start = if start_point.trim().is_empty() {
        "HEAD"
    } else {
        start_point.trim()
    };
    let args: Vec<&str> = if checkout {
        vec!["switch", "-c", name, start]
    } else {
        vec!["branch", "--", name, start]
    };
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(&args)
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Commits passed to cherry-pick / revert: at least one, none an option.
fn check_revs(commits: &[String]) -> Result<(), AppError> {
    if commits.is_empty() {
        return Err(AppError::Other("No commits given".into()));
    }
    if let Some(bad) = commits.iter().find(|c| c.is_empty() || c.starts_with('-')) {
        return Err(AppError::Other(format!("Invalid commit: {bad}")));
    }
    Ok(())
}

/// Move local `branch` forward to `to` (a branch, remote branch or commit),
/// refusing anything that is not a fast-forward. Works whether or not
/// `branch` is checked out.
pub fn fast_forward(repo_path: &Path, branch: &str, to: &str) -> Result<(), AppError> {
    if branch.is_empty() || branch.starts_with('-') || to.is_empty() || to.starts_with('-') {
        return Err(AppError::Other("Invalid branch".into()));
    }
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(repo_path)
            .args(args)
            .output()
    };
    let fail = |o: std::process::Output| {
        AppError::Git(String::from_utf8_lossy(&o.stderr).trim().to_string())
    };

    let current = git(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    if current.status.success() && String::from_utf8_lossy(&current.stdout).trim() == branch {
        let out = git(&["merge", "--ff-only", to])?;
        return if out.status.success() {
            Ok(())
        } else {
            Err(fail(out))
        };
    }

    let ancestor = git(&[
        "merge-base",
        "--is-ancestor",
        &format!("refs/heads/{branch}"),
        to,
    ])?;
    if !ancestor.status.success() {
        return Err(AppError::Other(format!(
            "{branch} cannot be fast-forwarded to {to}: they have diverged"
        )));
    }
    let target = git(&["rev-parse", "--verify", &format!("{to}^{{commit}}")])?;
    if !target.status.success() {
        return Err(fail(target));
    }
    let oid = String::from_utf8_lossy(&target.stdout).trim().to_string();
    let old = git(&["rev-parse", "--verify", &format!("refs/heads/{branch}")])?;
    if !old.status.success() {
        return Err(fail(old));
    }
    let old = String::from_utf8_lossy(&old.stdout).trim().to_string();
    let reason = format!("gitferrum: fast-forward to {to}");
    // Passing the old value makes the update fail if the branch moved meanwhile.
    let out = git(&[
        "update-ref",
        "-m",
        &reason,
        &format!("refs/heads/{branch}"),
        &oid,
        &old,
    ])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(fail(out))
    }
}

/// Get list of files with merge conflicts.
fn get_conflict_files(repo_path: &Path) -> Vec<String> {
    super::operation::conflict_files(repo_path)
}

/// Detect repository state (normal, merge, rebase, cherry-pick, revert).
pub fn get_repo_state(repo_path: &Path) -> String {
    super::operation::current_operation(repo_path)
        .as_str()
        .to_string()
}

/// Abort the operation in progress (merge, rebase, cherry-pick or revert).
pub fn abort_merge(repo_path: &Path) -> Result<(), AppError> {
    super::operation::abort_operation(repo_path)
}

/// Stage files for commit.
pub fn stage_files(repo_path: &Path, files: &[String]) -> Result<(), AppError> {
    if files.is_empty() {
        return Ok(());
    }

    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path).arg("add");
    for f in files {
        cmd.arg(f);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    Ok(())
}

/// Unstage files.
pub fn unstage_files(repo_path: &Path, files: &[String]) -> Result<(), AppError> {
    if files.is_empty() {
        return Ok(());
    }

    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path).args(["reset", "HEAD", "--"]);
    for f in files {
        cmd.arg(f);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    Ok(())
}

/// Create a commit with the given message.
#[cfg(test)]
pub fn commit(repo_path: &Path, message: &str) -> Result<String, AppError> {
    commit_with(repo_path, message, None, false)
}

/// `-S` / `--no-gpg-sign` for an explicit choice, nothing to follow config.
fn sign_flag(sign: Option<bool>) -> Option<&'static str> {
    sign.map(|s| if s { "-S" } else { "--no-gpg-sign" })
}

/// Commit the index. `sign` overrides commit.gpgsign for this commit;
/// `no_verify` skips the pre-commit and commit-msg hooks.
pub fn commit_with(
    repo_path: &Path,
    message: &str,
    sign: Option<bool>,
    no_verify: bool,
) -> Result<String, AppError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path).args(["commit", "-m", message]);
    if let Some(flag) = sign_flag(sign) {
        cmd.arg(flag);
    }
    if no_verify {
        cmd.arg("--no-verify");
    }
    let output = cmd.output()?;

    if !output.status.success() {
        return Err(crate::git::hooks::commit_failure(repo_path, &output));
    }

    // Get the new commit hash
    let hash_output = Command::new("git")
        .current_dir(repo_path)
        .args(["rev-parse", "HEAD"])
        .output()?;

    Ok(String::from_utf8_lossy(&hash_output.stdout)
        .trim()
        .to_string())
}

/// Checkout a branch.
pub fn checkout(repo_path: &Path, branch: &str) -> Result<(), AppError> {
    let lock_file = repo_path.join(".git/index.lock");
    if lock_file.exists() {
        let _ = std::fs::remove_file(&lock_file);
    }

    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["checkout", branch])
        .output()?;

    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    Ok(())
}

/// Stash changes.
pub fn stash_push(repo_path: &Path, message: Option<&str>) -> Result<(), AppError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path).args(["stash", "push"]);

    if let Some(msg) = message {
        cmd.args(["-m", msg]);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    Ok(())
}

/// Pop stash.
pub fn stash_pop(repo_path: &Path) -> Result<(), AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["stash", "pop"])
        .output()?;

    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }

    Ok(())
}

// ─── v0.2.0: Branch/Tag CRUD, Reset, Amend, Stash management ───

/// Delete a local branch. Use force=true for unmerged branches.
pub fn delete_branch(repo_path: &Path, name: &str, force: bool) -> Result<(), AppError> {
    let flag = if force { "-D" } else { "-d" };
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["branch", flag, name])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Rename a branch.
pub fn rename_branch(repo_path: &Path, old_name: &str, new_name: &str) -> Result<(), AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["branch", "-m", old_name, new_name])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Create a tag (annotated if message is provided, lightweight otherwise).
pub fn create_tag(
    repo_path: &Path,
    name: &str,
    commit: &str,
    message: Option<&str>,
    sign: bool,
) -> Result<(), AppError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path);
    if sign {
        // Signed tags are annotated: they need a message.
        cmd.args(["tag", "-s", name, commit, "-m", message.unwrap_or(name)]);
    } else if let Some(msg) = message {
        // --no-sign: tag.gpgsign would otherwise sign every annotated tag.
        cmd.args(["tag", "-a", "--no-sign", name, commit, "-m", msg]);
    } else {
        // Lightweight: tag.gpgsign must not turn it into a signed tag.
        cmd.args(["-c", "tag.gpgsign=false", "tag", name, commit]);
    }
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Delete a local tag.
pub fn delete_tag(repo_path: &Path, name: &str) -> Result<(), AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["tag", "-d", name])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Amend the last commit with a new message; `no_verify` skips the hooks.
pub fn amend_commit(
    repo_path: &Path,
    message: &str,
    sign: Option<bool>,
    no_verify: bool,
) -> Result<String, AppError> {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_path)
        .args(["commit", "--amend", "-m", message]);
    if let Some(flag) = sign_flag(sign) {
        cmd.arg(flag);
    }
    if no_verify {
        cmd.arg("--no-verify");
    }
    let output = cmd.output()?;
    if !output.status.success() {
        return Err(crate::git::hooks::commit_failure(repo_path, &output));
    }
    let hash = Command::new("git")
        .current_dir(repo_path)
        .args(["rev-parse", "HEAD"])
        .output()?;
    Ok(String::from_utf8_lossy(&hash.stdout).trim().to_string())
}

/// Reset to a specific commit.
pub fn reset(repo_path: &Path, commit: &str, mode: &str) -> Result<(), AppError> {
    let flag = match mode {
        "soft" => "--soft",
        "hard" => "--hard",
        _ => "--mixed",
    };
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["reset", flag, commit])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// Merge a branch into the current branch.
pub fn merge_branch(repo_path: &Path, branch: &str) -> Result<crate::types::PullResult, AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["merge", branch])
        .output()?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        return Ok(crate::types::PullResult {
            success: true,
            message: if stdout.is_empty() { stderr } else { stdout },
            has_conflicts: false,
            conflict_files: vec![],
        });
    }

    let conflicts = get_conflict_files(repo_path);
    if !conflicts.is_empty() {
        return Ok(crate::types::PullResult {
            success: false,
            message: "Merge conflicts detected".into(),
            has_conflicts: true,
            conflict_files: conflicts,
        });
    }

    Err(AppError::Git(if stderr.is_empty() {
        "Merge failed".into()
    } else {
        stderr
    }))
}

/// Cherry-pick a commit.
/// Cherry-pick `commits` in the order given (oldest first). On a conflict
/// git stops and the rest follow on continue.
pub fn cherry_pick(
    repo_path: &Path,
    commits: &[String],
) -> Result<crate::types::PullResult, AppError> {
    check_revs(commits)?;
    let output = Command::new("git")
        .current_dir(repo_path)
        .arg("cherry-pick")
        .args(commits)
        .output()?;

    if output.status.success() {
        return Ok(crate::types::PullResult {
            success: true,
            message: "Cherry-pick applied".into(),
            has_conflicts: false,
            conflict_files: vec![],
        });
    }

    let conflicts = get_conflict_files(repo_path);
    if !conflicts.is_empty() {
        return Ok(crate::types::PullResult {
            success: false,
            message: "Cherry-pick conflicts detected".into(),
            has_conflicts: true,
            conflict_files: conflicts,
        });
    }

    Err(AppError::Git(
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    ))
}

/// Discard changes for specific files.
/// tracked modified/deleted → git checkout -- <file>
/// untracked → git clean -f -- <file>
pub fn discard_files(
    repo_path: &Path,
    files: &[String],
    untracked_files: &[String],
) -> Result<serde_json::Value, AppError> {
    if !files.is_empty() {
        let mut cmd = Command::new("git");
        cmd.current_dir(repo_path).args(["checkout", "--", "--"]);
        for f in files {
            cmd.arg(f);
        }
        let output = cmd.output()?;
        if !output.status.success() {
            return Err(AppError::Git(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
    }

    if !untracked_files.is_empty() {
        let mut cmd = Command::new("git");
        cmd.current_dir(repo_path).args(["clean", "-f", "--"]);
        for f in untracked_files {
            cmd.arg(f);
        }
        let output = cmd.output()?;
        if !output.status.success() {
            return Err(AppError::Git(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
    }

    Ok(serde_json::json!({"success": true}))
}

/// Discard ALL unstaged changes + untracked files.
/// git checkout -- .  (tracked)
/// git clean -fd      (untracked)
pub fn discard_all(repo_path: &Path) -> Result<serde_json::Value, AppError> {
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["checkout", "--", "."])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["clean", "-fd"])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    Ok(serde_json::json!({"success": true}))
}

/// Get global git config values for user.name and user.email.
pub fn get_git_config() -> Result<(String, String), AppError> {
    let name = Command::new("git")
        .args(["config", "--global", "user.name"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let email = Command::new("git")
        .args(["config", "--global", "user.email"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    Ok((name, email))
}

/// Set global git config values for user.name and user.email.
pub fn set_git_config(name: &str, email: &str) -> Result<(), AppError> {
    let output = Command::new("git")
        .args(["config", "--global", "user.name", name])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    let output = Command::new("git")
        .args(["config", "--global", "user.email", email])
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    Ok(())
}

/// Revert a commit.
/// Revert `commits` in the order given (newest first), one commit each.
pub fn revert_commits(
    repo_path: &Path,
    commits: &[String],
) -> Result<crate::types::PullResult, AppError> {
    check_revs(commits)?;
    let output = Command::new("git")
        .current_dir(repo_path)
        .args(["revert", "--no-edit"])
        .args(commits)
        .output()?;

    if output.status.success() {
        return Ok(crate::types::PullResult {
            success: true,
            message: "Commit reverted".into(),
            has_conflicts: false,
            conflict_files: vec![],
        });
    }

    let conflicts = get_conflict_files(repo_path);
    if !conflicts.is_empty() {
        return Ok(crate::types::PullResult {
            success: false,
            message: "Revert conflicts detected".into(),
            has_conflicts: true,
            conflict_files: conflicts,
        });
    }

    Err(AppError::Git(
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Create a temporary clone of the fixture repo for destructive tests.
    fn create_temp_repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let fixture = crate::test_support::fixture_repo();

        // Clone the fixture to a temp dir
        let output = Command::new("git")
            .args([
                "clone",
                fixture.to_str().unwrap(),
                tmp.path().to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Failed to clone fixture: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        // Configure git user
        Command::new("git")
            .current_dir(tmp.path())
            .args(["config", "user.email", "test@test.com"])
            .output()
            .unwrap();
        Command::new("git")
            .current_dir(tmp.path())
            .args(["config", "user.name", "Test User"])
            .output()
            .unwrap();

        tmp
    }

    #[test]
    fn test_stage_and_commit() {
        let tmp = create_temp_repo();
        let repo_path = tmp.path();

        // Create a new file
        fs::write(repo_path.join("new_file.txt"), "test content").unwrap();

        // Stage it
        stage_files(repo_path, &["new_file.txt".to_string()]).unwrap();

        // Verify it's staged
        let output = Command::new("git")
            .current_dir(repo_path)
            .args(["diff", "--cached", "--name-only"])
            .output()
            .unwrap();
        let staged = String::from_utf8_lossy(&output.stdout);
        assert!(staged.contains("new_file.txt"));

        // Commit it
        let hash = commit(repo_path, "Test commit from Rust tests").unwrap();
        assert_eq!(hash.len(), 40, "Commit hash should be 40 chars");

        // Verify the commit exists
        let output = Command::new("git")
            .current_dir(repo_path)
            .args(["log", "-1", "--format=%s"])
            .output()
            .unwrap();
        let msg = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert_eq!(msg, "Test commit from Rust tests");
    }

    #[test]
    fn test_unstage_files() {
        let tmp = create_temp_repo();
        let repo_path = tmp.path();

        // Create and stage a file
        fs::write(repo_path.join("to_unstage.txt"), "content").unwrap();
        stage_files(repo_path, &["to_unstage.txt".to_string()]).unwrap();

        // Unstage it
        unstage_files(repo_path, &["to_unstage.txt".to_string()]).unwrap();

        // Verify it's no longer staged
        let output = Command::new("git")
            .current_dir(repo_path)
            .args(["diff", "--cached", "--name-only"])
            .output()
            .unwrap();
        let staged = String::from_utf8_lossy(&output.stdout);
        assert!(!staged.contains("to_unstage.txt"));
    }

    #[test]
    fn test_checkout_branch() {
        let tmp = create_temp_repo();
        let repo_path = tmp.path();

        // We should be on main initially
        let output = Command::new("git")
            .current_dir(repo_path)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output()
            .unwrap();
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert_eq!(branch, "main");

        // Checkout feature-branch
        checkout(repo_path, "feature-branch").unwrap();

        let output = Command::new("git")
            .current_dir(repo_path)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output()
            .unwrap();
        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
        assert_eq!(branch, "feature-branch");
    }

    #[test]
    fn checks_out_a_remote_branch_whether_or_not_a_local_one_exists() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        run(r, &["switch", "-q", "-c", "feature"]);
        commit_file(r, "f.txt", "f\n", "on feature");
        // Stand in for a fetched remote branch, then drop the local one.
        run(r, &["remote", "add", "origin", "https://example.com/x.git"]);
        run(r, &["update-ref", "refs/remotes/origin/feature", "feature"]);
        run(r, &["switch", "-q", "main"]);
        run(r, &["branch", "-q", "-D", "feature"]);

        checkout_remote_branch(r, "origin/feature").unwrap();
        assert_eq!(run(r, &["branch", "--show-current"]).trim(), "feature");
        assert_eq!(
            run(r, &["rev-parse", "--abbrev-ref", "feature@{u}"]).trim(),
            "origin/feature"
        );

        // Again from main: the local branch exists now, and is checked out
        // (git's "already exists" may be in any language).
        run(r, &["switch", "-q", "main"]);
        checkout_remote_branch(r, "origin/feature").unwrap();
        assert_eq!(run(r, &["branch", "--show-current"]).trim(), "feature");

        assert!(checkout_remote_branch(r, "origin").is_err());
        assert!(checkout_remote_branch(r, "origin/-x").is_err());
    }

    #[test]
    fn test_stash_push_and_pop() {
        let tmp = create_temp_repo();
        let repo_path = tmp.path();

        // Create a modification
        fs::write(repo_path.join("stash_test.txt"), "stash me").unwrap();
        stage_files(repo_path, &["stash_test.txt".to_string()]).unwrap();

        // Stash
        stash_push(repo_path, Some("test stash")).unwrap();

        // File should be gone
        assert!(!repo_path.join("stash_test.txt").exists());

        // Pop stash
        stash_pop(repo_path).unwrap();

        // File should be back
        assert!(repo_path.join("stash_test.txt").exists());
    }

    #[test]
    fn create_branch_at_commit_with_and_without_checkout() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "one");
        commit_file(r, "a.txt", "2\n", "two");
        let head = |r: &Path| run(r, &["rev-parse", "--abbrev-ref", "HEAD"]);

        create_branch(r, "side", "HEAD~1", false).unwrap();
        assert_eq!(head(r).trim(), "main");
        assert_eq!(run(r, &["log", "-1", "--format=%s", "side"]).trim(), "one");

        create_branch(r, " feature/x ", "", true).unwrap();
        assert_eq!(head(r).trim(), "feature/x");

        assert!(create_branch(r, "side", "", false).is_err());
        assert!(create_branch(r, "bad..name", "", false).is_err());
        assert!(create_branch(r, "-x", "", false).is_err());
        assert!(create_branch(r, "  ", "", false).is_err());
    }

    #[test]
    fn fast_forward_current_and_other_branches() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "one");
        run(r, &["branch", "behind"]);
        commit_file(r, "a.txt", "2\n", "two");
        let tip = |b: &str| run(r, &["rev-parse", b]).trim().to_string();

        // Not checked out: the ref moves, HEAD stays on main.
        fast_forward(r, "behind", "main").unwrap();
        assert_eq!(tip("behind"), tip("main"));
        assert_eq!(run(r, &["symbolic-ref", "--short", "HEAD"]).trim(), "main");

        // Checked out: a real ff merge that updates the working tree.
        run(r, &["switch", "-q", "-c", "ahead"]);
        commit_file(r, "a.txt", "3\n", "three");
        run(r, &["switch", "-q", "main"]);
        fast_forward(r, "main", "ahead").unwrap();
        assert_eq!(tip("main"), tip("ahead"));
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "3\n");

        // Diverged: refused, nothing moves.
        run(r, &["switch", "-q", "-c", "diverged", "HEAD~2"]);
        commit_file(r, "b.txt", "x\n", "elsewhere");
        run(r, &["switch", "-q", "main"]);
        let before = tip("diverged");
        assert!(fast_forward(r, "diverged", "main").is_err());
        assert_eq!(tip("diverged"), before);
        assert!(fast_forward(r, "-x", "main").is_err());
    }

    #[test]
    fn cherry_pick_and_revert_several_commits() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        run(r, &["switch", "-q", "-c", "src"]);
        commit_file(r, "b.txt", "b\n", "add b");
        commit_file(r, "c.txt", "c\n", "add c");
        let b = run(r, &["rev-parse", "HEAD~1"]).trim().to_string();
        let c = run(r, &["rev-parse", "HEAD"]).trim().to_string();
        run(r, &["switch", "-q", "main"]);

        let res = cherry_pick(r, &[b.clone(), c.clone()]).unwrap();
        assert!(res.success);
        let log = run(r, &["log", "--format=%s"]);
        assert_eq!(log.lines().collect::<Vec<_>>(), ["add c", "add b", "base"]);

        let head = run(r, &["rev-parse", "HEAD"]).trim().to_string();
        let prev = run(r, &["rev-parse", "HEAD~1"]).trim().to_string();
        let res = revert_commits(r, &[head, prev]).unwrap();
        assert!(res.success);
        assert!(!r.join("b.txt").exists() && !r.join("c.txt").exists());
        assert_eq!(run(r, &["rev-list", "--count", "HEAD"]).trim(), "5");

        assert!(cherry_pick(r, &[]).is_err());
        assert!(revert_commits(r, &["--abort".into()]).is_err());
    }
}
