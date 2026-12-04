//! Git commands that talk to a remote (clone, fetch, pull, push).
//!
//! Every command runs with `--progress`, so its stderr streams phases like
//! "Receiving objects:  45% (450/1000)". They are parsed and reported while
//! the command runs. A command can be cancelled by id, and is stopped when it
//! has been silent for too long (a stalled connection), not after a fixed total
//! time, so a large clone that keeps making progress is never cut short.
//!
//! HTTPS credentials typed in the app reach git through an inline credential
//! helper that reads them from the child's environment: they never appear in
//! arguments, URLs or files. With `remember`, the user's own helpers (such as
//! the macOS keychain) stay configured after ours, so git stores the
//! credentials there once they work.

use crate::error::AppError;
use crate::git::operation;
use crate::types::{PullResult, PushStatus};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// How long a network command may stay silent before it is stopped.
const IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// Answers git's `get` request from the environment and ignores
/// `store`/`erase`, so it never writes anything itself.
const CRED_HELPER: &str =
    "!f() { test \"$1\" = get || exit 0; printf 'username=%s\\npassword=%s\\n' \"$GF_GIT_USERNAME\" \"$GF_GIT_PASSWORD\"; }; f";

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// Let the user's own credential helpers store them once they work.
    #[serde(default)]
    pub remember: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct NetworkProgress {
    pub id: String,
    pub phase: String,
    pub percent: Option<u8>,
    pub detail: String,
}

pub type ProgressFn = Box<dyn Fn(NetworkProgress) + Send + 'static>;

#[derive(Default)]
pub struct NetOptions {
    pub op_id: Option<String>,
    pub credentials: Option<Credentials>,
    pub on_progress: Option<ProgressFn>,
    pub idle_timeout: Option<Duration>,
}

#[derive(Debug)]
pub struct NetOutput {
    pub success: bool,
    /// Stderr without progress lines.
    pub stderr: String,
}

static RUNNING: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Ask a running command to stop. Returns whether it was running.
pub fn cancel(op_id: &str) -> bool {
    match RUNNING.lock().get(op_id) {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// Removes the cancel flag when the command ends, however it ends.
struct Registration(Option<String>);

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(id) = &self.0 {
            RUNNING.lock().remove(id);
        }
    }
}

fn net(code: &'static str, detail: impl Into<String>) -> AppError {
    AppError::Network {
        code,
        detail: detail.into(),
    }
}

/// Parse one git progress line into (phase, percent, detail).
pub fn parse_progress(line: &str) -> Option<(String, Option<u8>, String)> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").map(str::trim).unwrap_or(line);
    let (phase, rest) = line.split_once(':')?;
    let phase = phase.trim();
    if phase.is_empty() || !phase.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
        return None;
    }
    let rest = rest.trim();
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let percent = rest
        .split_once('%')
        .and_then(|(n, _)| n.trim().parse::<u8>().ok())
        .filter(|p| *p <= 100);
    Some((phase.to_string(), percent, rest.to_string()))
}

/// The helpers in effect, from `git config --get-all credential.helper`
/// output: an empty value resets the list.
pub fn effective_helpers(config_output: &str) -> Vec<String> {
    let mut helpers = Vec::new();
    for line in config_output.lines() {
        if line.trim().is_empty() {
            helpers.clear();
        } else {
            helpers.push(line.to_string());
        }
    }
    helpers
}

fn configured_helpers(cwd: Option<&Path>) -> Vec<String> {
    let mut cmd = Command::new("git");
    cmd.args(["config", "--get-all", "credential.helper"]);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.output()
        .ok()
        .map(|o| effective_helpers(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Make ssh fail instead of waiting for a passphrase or host-key answer
/// nobody can give, unless the user set up their own ssh command.
fn ssh_batch_mode(cwd: Option<&Path>) -> bool {
    if std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() {
        return false;
    }
    let mut cmd = Command::new("git");
    cmd.args(["config", "--get", "core.sshCommand"]);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    !cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

/// Run a network git command to completion (blocking).
pub fn run(args: &[&str], cwd: Option<&Path>, opts: NetOptions) -> Result<NetOutput, AppError> {
    let mut cmd = Command::new("git");
    if let Some(creds) = &opts.credentials {
        let keep = if creds.remember {
            configured_helpers(cwd)
        } else {
            Vec::new()
        };
        cmd.args(["-c", "credential.helper="]);
        cmd.arg("-c")
            .arg(format!("credential.helper={CRED_HELPER}"));
        for helper in keep {
            cmd.arg("-c").arg(format!("credential.helper={helper}"));
        }
        cmd.env("GF_GIT_USERNAME", &creds.username);
        cmd.env("GF_GIT_PASSWORD", &creds.password);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        // Network commands report everything on stderr.
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        // Stable English messages, which the error checks below rely on.
        .env("LC_ALL", "C")
        .env("LANGUAGE", "C");
    if ssh_batch_mode(cwd) {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Git(format!("Failed to start git: {e}")))?;

    let cancelled = Arc::new(AtomicBool::new(false));
    let _registration = Registration(opts.op_id.clone().inspect(|id| {
        RUNNING.lock().insert(id.clone(), cancelled.clone());
    }));
    let last_activity = Arc::new(Mutex::new(Instant::now()));

    let mut stderr_pipe = child.stderr.take();
    let activity = last_activity.clone();
    let op_id = opts.op_id.clone().unwrap_or_default();
    let on_progress = opts.on_progress;
    let stderr_thread = std::thread::spawn(move || {
        let mut kept = String::new();
        let mut line = Vec::new();
        let mut last: Option<(String, Option<u8>)> = None;
        let mut chunk = [0u8; 4096];
        let mut flush = |line: &mut Vec<u8>, kept: &mut String| {
            let text = String::from_utf8_lossy(line).to_string();
            line.clear();
            if text.trim().is_empty() {
                return;
            }
            match parse_progress(&text) {
                Some((phase, percent, detail)) => {
                    let key = (phase.clone(), percent);
                    if last.as_ref() != Some(&key) {
                        last = Some(key);
                        if let Some(cb) = &on_progress {
                            cb(NetworkProgress {
                                id: op_id.clone(),
                                phase,
                                percent,
                                detail,
                            });
                        }
                    }
                }
                None => {
                    kept.push_str(text.trim_end());
                    kept.push('\n');
                }
            }
        };
        let Some(pipe) = stderr_pipe.as_mut() else {
            return kept;
        };
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    *activity.lock() = Instant::now();
                    for &b in &chunk[..n] {
                        if b == b'\r' || b == b'\n' {
                            flush(&mut line, &mut kept);
                        } else {
                            line.push(b);
                        }
                    }
                }
            }
        }
        flush(&mut line, &mut kept);
        kept
    });

    let idle = opts.idle_timeout.unwrap_or(IDLE_TIMEOUT);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(AppError::Git(format!("Git process error: {e}"))),
        }
        // On cancel or timeout the reader threads are left to finish on
        // their own: a helper process may hold the pipes open a while longer.
        if cancelled.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(net("cancelled", "Operation cancelled"));
        }
        if last_activity.lock().elapsed() > idle {
            let _ = child.kill();
            let _ = child.wait();
            return Err(net(
                "timeout",
                format!("No response from the remote for {}s", idle.as_secs()),
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };

    let stderr = stderr_thread.join().unwrap_or_default();
    Ok(NetOutput {
        success: status.success(),
        stderr: stderr.trim().to_string(),
    })
}

/// Turn a failed network command's stderr into an error the UI can act on.
pub fn classify_failure(stderr: &str, fallback: &str) -> AppError {
    let lower = stderr.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let detail = if stderr.trim().is_empty() {
        fallback.to_string()
    } else {
        stderr.trim().to_string()
    };

    if has(&[
        "permission denied (publickey",
        "host key verification failed",
        "could not read from remote repository",
    ]) && !lower.contains("https://")
    {
        return net("ssh-auth", detail);
    }
    if has(&[
        "authentication failed",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "invalid username or password",
        "returned error: 401",
        "returned error: 403",
    ]) {
        return net("auth-required", detail);
    }
    if has(&[
        "repository not found",
        "does not appear to be a git repository",
        "returned error: 404",
    ]) {
        return net("not-found", detail);
    }
    if has(&[
        "could not resolve host",
        "failed to connect",
        "connection timed out",
        "connection refused",
        "network is unreachable",
    ]) {
        return net("offline", detail);
    }
    AppError::Git(detail)
}

fn check(out: NetOutput, fallback: &str) -> Result<NetOutput, AppError> {
    if out.success {
        Ok(out)
    } else {
        Err(classify_failure(&out.stderr, fallback))
    }
}

// ─── Commands ───────────────────────────────────────────────────────────────

pub fn clone(url: &str, dest: &Path, opts: NetOptions) -> Result<(), AppError> {
    let existed = dest.exists();
    let dest_str = dest.to_string_lossy().to_string();
    let result = run(&["clone", "--progress", "--", url, &dest_str], None, opts)
        .and_then(|out| check(out, "Clone failed"));
    if result.is_err() && !existed && dest.exists() {
        // A cancelled or failed clone leaves a partial folder behind.
        let _ = std::fs::remove_dir_all(dest);
    }
    result.map(|_| ())
}

/// Fetch one remote, or all of them. Tags follow the fetched branches as
/// usual: `--tags` together with `--prune` would delete unpushed local tags.
pub fn fetch(repo: &Path, remote: Option<&str>, opts: NetOptions) -> Result<(), AppError> {
    let mut args = vec!["fetch", "--progress", "--prune"];
    match remote {
        Some(r) => args.push(r),
        None => args.push("--all"),
    }
    check(run(&args, Some(repo), opts)?, "Fetch failed").map(|_| ())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PullMode {
    #[default]
    Merge,
    Rebase,
    FfOnly,
}

fn config_value(repo: &Path, key: &str) -> Option<String> {
    let out = operation::git(repo, &["config", "--get", key]).ok()?;
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !value.is_empty()).then_some(value)
}

fn current_branch(repo: &Path) -> Result<String, AppError> {
    let out = operation::git(repo, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !name.is_empty() {
        Ok(name)
    } else {
        Err(net("detached-head", "HEAD is not on a branch"))
    }
}

/// Fetch the current branch's upstream remote and integrate `@{u}`.
pub fn pull(repo: &Path, mode: PullMode, opts: NetOptions) -> Result<PullResult, AppError> {
    let branch = current_branch(repo)?;
    let remote = config_value(repo, &format!("branch.{branch}.remote"));
    let merge = config_value(repo, &format!("branch.{branch}.merge"));
    let Some(remote) = remote.filter(|_| merge.is_some()) else {
        return Err(net("no-upstream", branch));
    };
    // "." is a local upstream: nothing to download.
    if remote != "." {
        fetch(repo, Some(&remote), opts)?;
    }
    let args: &[&str] = match mode {
        PullMode::Merge => &["merge", "--no-edit", "--autostash", "@{u}"],
        PullMode::FfOnly => &["merge", "--ff-only", "--autostash", "@{u}"],
        PullMode::Rebase => &["rebase", "--autostash", "@{u}"],
    };
    let out = operation::git(repo, args)?;
    if mode == PullMode::FfOnly && !out.status.success() {
        return Err(net(
            "not-fast-forward",
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    operation::outcome(repo, out, "Pulled")
}

/// Remote a push goes to when the branch has no upstream yet: "origin"
/// when it exists, otherwise the first remote.
pub fn default_remote(repo: &Path) -> Option<String> {
    let out = operation::git(repo, &["remote"]).ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let remotes: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    remotes
        .iter()
        .find(|r| **r == "origin")
        .or(remotes.first())
        .map(|r| r.to_string())
}

pub fn push_status(repo: &Path) -> Result<PushStatus, AppError> {
    let branch = current_branch(repo)?;
    let upstream_remote = config_value(repo, &format!("branch.{branch}.remote"))
        .filter(|r| r != ".")
        .filter(|_| config_value(repo, &format!("branch.{branch}.merge")).is_some());
    let remote = upstream_remote.clone().or_else(|| default_remote(repo));
    Ok(PushStatus {
        has_upstream: upstream_remote.is_some(),
        has_remote: remote.is_some(),
        branch_name: branch,
        remote_name: remote.unwrap_or_default(),
    })
}

/// Push a branch. `force` uses `--force-with-lease --force-if-includes`,
/// which refuses to drop remote commits this repository has not seen, even
/// after a background fetch updated the remote-tracking ref.
pub fn push(
    repo: &Path,
    remote: &str,
    branch: &str,
    set_upstream: bool,
    force: bool,
    opts: NetOptions,
) -> Result<(), AppError> {
    if remote.is_empty() {
        return Err(net("no-remote", "No remote configured"));
    }
    let mut args = vec!["push", "--progress"];
    if set_upstream {
        args.push("--set-upstream");
    }
    if force {
        args.extend(["--force-with-lease", "--force-if-includes"]);
    }
    args.extend([remote, branch]);
    let out = run(&args, Some(repo), opts)?;
    if out.success {
        return Ok(());
    }
    let lower = out.stderr.to_lowercase();
    if lower.contains("(fetch first)")
        || lower.contains("(non-fast-forward)")
        || lower.contains("(stale info)")
    {
        return Err(net("push-rejected", out.stderr));
    }
    Err(classify_failure(&out.stderr, "Push failed"))
}

/// Delete a branch or tag on a remote (`refs/heads/x` or `refs/tags/x`).
pub fn delete_remote_ref(
    repo: &Path,
    remote: &str,
    refname: &str,
    opts: NetOptions,
) -> Result<(), AppError> {
    check(
        run(
            &["push", "--progress", remote, "--delete", refname],
            Some(repo),
            opts,
        )?,
        "Delete failed",
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};
    use std::path::PathBuf;

    #[test]
    fn parses_progress_lines() {
        assert_eq!(
            parse_progress("Receiving objects:  45% (450/1000), 1.20 MiB | 600.00 KiB/s"),
            Some((
                "Receiving objects".into(),
                Some(45),
                "45% (450/1000), 1.20 MiB | 600.00 KiB/s".into()
            ))
        );
        assert_eq!(
            parse_progress("remote: Counting objects: 100% (5/5), done."),
            Some((
                "Counting objects".into(),
                Some(100),
                "100% (5/5), done.".into()
            ))
        );
        assert_eq!(
            parse_progress("remote: Enumerating objects: 7, done.").map(|p| p.1),
            Some(None)
        );
        assert_eq!(parse_progress("fatal: repository 'x' not found"), None);
        assert_eq!(parse_progress("To github.com:me/repo.git"), None);
        assert_eq!(parse_progress("error: failed to push some refs"), None);
    }

    #[test]
    fn helper_list_honours_resets() {
        assert_eq!(effective_helpers("osxkeychain\n"), vec!["osxkeychain"]);
        assert_eq!(
            effective_helpers("osxkeychain\n\n!gh auth git-credential\n"),
            vec!["!gh auth git-credential"]
        );
        assert!(effective_helpers("store\n\n").is_empty());
    }

    #[test]
    fn inline_helper_answers_get_from_the_environment() {
        use std::io::Write;
        let mut child = Command::new("git")
            .args(["-c", "credential.helper="])
            .arg("-c")
            .arg(format!("credential.helper={CRED_HELPER}"))
            .args(["credential", "fill"])
            .env("GF_GIT_USERNAME", "me")
            .env("GF_GIT_PASSWORD", "p a$s'w\"d")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"protocol=https\nhost=example.com\n\n")
            .unwrap();
        let out = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
        assert!(out.contains("username=me\n"), "{out}");
        assert!(out.contains("password=p a$s'w\"d\n"), "{out}");
    }

    #[test]
    fn classifies_failures() {
        let code = |s: &str| match classify_failure(s, "x") {
            AppError::Network { code, .. } => code,
            _ => "plain",
        };
        assert_eq!(code("fatal: could not read Username for 'https://github.com': terminal prompts disabled"), "auth-required");
        assert_eq!(
            code(
                "remote: Invalid username or token.\nfatal: Authentication failed for 'https://x'"
            ),
            "auth-required"
        );
        assert_eq!(code("git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository."), "ssh-auth");
        assert_eq!(code("ERROR: Repository not found."), "not-found");
        assert_eq!(
            code("fatal: unable to access 'https://x/': Could not resolve host: x"),
            "offline"
        );
        assert_eq!(code("fatal: something else"), "plain");
    }

    /// A bare "remote" plus a clone of it to work in.
    fn remote_and_clone() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let seed = new_repo();
        commit_file(seed.path(), "a.txt", "one\n", "first");
        let bare = root.path().join("remote.git");
        git_run(
            root.path(),
            &[
                "clone",
                "--bare",
                &seed.path().to_string_lossy(),
                "remote.git",
            ],
        );
        let work = root.path().join("work");
        clone(&bare.to_string_lossy(), &work, NetOptions::default()).unwrap();
        for (k, v) in [
            ("user.name", "Test"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git_run(&work, &["config", k, v]);
        }
        (root, bare, work)
    }

    /// Push a new commit to the remote from a second clone.
    fn push_from_other(root: &Path, bare: &Path, file: &str, content: &str) {
        let other = root.join(format!("other-{file}"));
        clone(&bare.to_string_lossy(), &other, NetOptions::default()).unwrap();
        for (k, v) in [
            ("user.name", "Other"),
            ("user.email", "o@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git_run(&other, &["config", k, v]);
        }
        commit_file(&other, file, content, &format!("other {file}"));
        push(
            &other,
            "origin",
            "HEAD",
            false,
            false,
            NetOptions::default(),
        )
        .unwrap();
    }

    #[test]
    fn clone_reports_progress_and_fetch_pull_push_work() {
        let (root, bare, work) = remote_and_clone();
        assert!(work.join("a.txt").exists());

        let status = push_status(&work).unwrap();
        assert!(status.has_upstream);
        assert_eq!(status.remote_name, "origin");

        push_from_other(root.path(), &bare, "b.txt", "two\n");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        fetch(
            &work,
            None,
            NetOptions {
                op_id: Some("t1".into()),
                on_progress: Some(Box::new(move |p| sink.lock().push(p))),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(seen.lock().iter().all(|p| p.id == "t1"));

        let result = pull(&work, PullMode::FfOnly, NetOptions::default()).unwrap();
        assert!(result.success);
        assert!(work.join("b.txt").exists());

        commit_file(&work, "c.txt", "three\n", "local");
        push(&work, "origin", "HEAD", false, false, NetOptions::default()).unwrap();
    }

    #[test]
    fn diverged_branch_is_rejected_then_pulled_with_rebase() {
        let (root, bare, work) = remote_and_clone();
        push_from_other(root.path(), &bare, "remote.txt", "r\n");
        commit_file(&work, "local.txt", "l\n", "local");

        match push(&work, "origin", "HEAD", false, false, NetOptions::default()) {
            Err(AppError::Network {
                code: "push-rejected",
                ..
            }) => {}
            other => panic!("expected push-rejected, got {other:?}"),
        }
        match pull(&work, PullMode::FfOnly, NetOptions::default()) {
            Err(AppError::Network {
                code: "not-fast-forward",
                ..
            }) => {}
            other => panic!("expected not-fast-forward, got {other:?}"),
        }
        let result = pull(&work, PullMode::Rebase, NetOptions::default()).unwrap();
        assert!(result.success);
        assert!(work.join("remote.txt").exists() && work.join("local.txt").exists());
        push(&work, "origin", "HEAD", false, false, NetOptions::default()).unwrap();
    }

    #[test]
    fn force_push_with_lease_replaces_seen_history() {
        let (_root, _bare, work) = remote_and_clone();
        commit_file(&work, "x.txt", "x\n", "to amend");
        push(&work, "origin", "HEAD", false, false, NetOptions::default()).unwrap();
        git_run(&work, &["commit", "--amend", "-m", "amended"]);
        assert!(push(&work, "origin", "HEAD", false, false, NetOptions::default()).is_err());
        push(&work, "origin", "HEAD", false, true, NetOptions::default()).unwrap();
    }

    #[test]
    fn pull_without_upstream_is_reported() {
        let (_root, _bare, work) = remote_and_clone();
        git_run(&work, &["checkout", "-q", "-b", "lonely"]);
        match pull(&work, PullMode::Merge, NetOptions::default()) {
            Err(AppError::Network {
                code: "no-upstream",
                detail,
            }) => assert_eq!(detail, "lonely"),
            other => panic!("expected no-upstream, got {other:?}"),
        }
        let status = push_status(&work).unwrap();
        assert!(!status.has_upstream && status.has_remote);
    }

    #[test]
    fn pull_merge_stops_on_conflicts() {
        let (root, bare, work) = remote_and_clone();
        push_from_other(root.path(), &bare, "a.txt", "theirs\n");
        commit_file(&work, "a.txt", "ours\n", "ours");
        let result = pull(&work, PullMode::Merge, NetOptions::default()).unwrap();
        assert!(result.has_conflicts);
        assert_eq!(result.conflict_files, vec!["a.txt"]);
    }

    #[test]
    fn failed_clone_removes_partial_folder_and_cancel_unknown_is_false() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("nope");
        let missing = root.path().join("missing.git");
        assert!(clone(&missing.to_string_lossy(), &dest, NetOptions::default()).is_err());
        assert!(!dest.exists());
        assert!(!cancel("no-such-op"));
    }

    #[test]
    fn idle_timeout_stops_a_silent_command() {
        // An alias that sleeps silently stands in for a stalled connection.
        let repo = new_repo();
        let err = run(
            &["-c", "alias.wait=!sleep 2", "wait"],
            Some(repo.path()),
            NetOptions {
                idle_timeout: Some(Duration::from_millis(200)),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            AppError::Network {
                code: "timeout",
                ..
            }
        ));
    }
}
