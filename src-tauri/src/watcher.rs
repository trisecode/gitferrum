use notify_debouncer_mini::DebouncedEventKind;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tauri::Emitter;

pub struct WatcherHandle {
    stop_tx: mpsc::Sender<()>,
}

impl WatcherHandle {
    pub fn stop(&self) {
        let _ = self.stop_tx.send(());
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    /// Not worth a refresh.
    Ignore,
    /// Refs, HEAD, index or an operation's state changed.
    Git,
    /// A file in the working tree (may still be gitignored).
    WorkTree(PathBuf),
}

/// What a changed path means, relative to the repository root.
fn classify(repo: &Path, path: &Path) -> Change {
    let Ok(rel) = path.strip_prefix(repo) else {
        return Change::Ignore;
    };
    let mut parts = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string());
    let Some(first) = parts.next() else {
        return Change::Ignore;
    };
    if first != ".git" {
        return Change::WorkTree(rel.to_path_buf());
    }
    let rest: Vec<String> = parts.collect();
    let Some(top) = rest.first() else {
        return Change::Ignore;
    };
    // Lock files come and go during every git command; the final rename
    // onto the real file is what signals a change.
    if rest.last().is_some_and(|name| name.ends_with(".lock")) {
        return Change::Ignore;
    }
    match top.as_str() {
        "HEAD" | "index" | "packed-refs" | "refs" | "MERGE_HEAD" | "CHERRY_PICK_HEAD"
        | "REVERT_HEAD" | "rebase-merge" | "rebase-apply" => Change::Git,
        // objects, logs, FETCH_HEAD, ORIG_HEAD, hooks, config, our own work dir...
        _ => Change::Ignore,
    }
}

/// The paths git ignores, from `git check-ignore`.
fn ignored(repo: &Path, paths: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(mut child) = Command::new("git")
        .current_dir(repo)
        .args(["check-ignore", "-z", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        for p in paths {
            let _ = stdin.write_all(p.to_string_lossy().as_bytes());
            let _ = stdin.write_all(b"\0");
        }
    }
    let Ok(out) = child.wait_with_output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Whether a batch of changed paths calls for a refresh.
fn is_meaningful(repo: &Path, paths: &[PathBuf]) -> bool {
    let mut work_tree = Vec::new();
    for path in paths {
        match classify(repo, path) {
            Change::Git => return true,
            Change::WorkTree(rel) => work_tree.push(rel),
            Change::Ignore => {}
        }
    }
    if work_tree.is_empty() {
        return false;
    }
    // Build output, node_modules and the like change a lot and never show up
    // in status: only refresh when something git tracks or would list moved.
    let skip = ignored(repo, &work_tree);
    work_tree.iter().any(|p| !skip.contains(p))
}

pub fn start_watcher<R: tauri::Runtime>(
    app_handle: tauri::AppHandle<R>,
    repo_path: PathBuf,
) -> WatcherHandle {
    let (stop_tx, stop_rx) = mpsc::channel();
    let path_payload = repo_path.to_string_lossy().to_string();
    // Events arrive with canonical paths (e.g. /private/var on macOS).
    let root = repo_path
        .canonicalize()
        .unwrap_or_else(|_| repo_path.clone());

    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();

        let mut debouncer =
            match notify_debouncer_mini::new_debouncer(Duration::from_millis(500), tx) {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("Failed to create file watcher: {}", e);
                    return;
                }
            };

        if let Err(e) = debouncer
            .watcher()
            .watch(&repo_path, notify::RecursiveMode::Recursive)
        {
            eprintln!("Failed to watch path: {}", e);
            return;
        }

        loop {
            if stop_rx.try_recv().is_ok() {
                break;
            }

            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(Ok(events)) => {
                    let paths: Vec<PathBuf> = events
                        .iter()
                        .filter(|e| e.kind == DebouncedEventKind::Any)
                        .map(|e| e.path.clone())
                        .collect();
                    let meaningful = is_meaningful(&root, &paths)
                        || (root != repo_path && is_meaningful(&repo_path, &paths));
                    if meaningful {
                        let _ = app_handle.emit("repo-changed", &path_payload);
                    }
                }
                Ok(Err(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    WatcherHandle { stop_tx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{new_repo, run};

    #[test]
    fn classifies_git_dir_changes() {
        let repo = Path::new("/r");
        let c = |p: &str| classify(repo, &repo.join(p));
        assert_eq!(c(".git/HEAD"), Change::Git);
        assert_eq!(c(".git/refs/heads/main"), Change::Git);
        assert_eq!(c(".git/index"), Change::Git);
        assert_eq!(c(".git/rebase-merge/done"), Change::Git);
        assert_eq!(c(".git/index.lock"), Change::Ignore);
        assert_eq!(c(".git/refs/heads/main.lock"), Change::Ignore);
        assert_eq!(c(".git/objects/ab/cdef"), Change::Ignore);
        assert_eq!(c(".git/logs/HEAD"), Change::Ignore);
        assert_eq!(c(".git/FETCH_HEAD"), Change::Ignore);
        assert_eq!(c(".git/gitferrum-rebase/todo"), Change::Ignore);
        assert_eq!(
            c("src/main.rs"),
            Change::WorkTree(PathBuf::from("src/main.rs"))
        );
        assert_eq!(classify(repo, Path::new("/elsewhere/x")), Change::Ignore);
    }

    #[test]
    fn ignored_files_do_not_trigger_a_refresh() {
        let tmp = new_repo();
        let r = tmp.path();
        std::fs::write(r.join(".gitignore"), "target/\n*.log\n").unwrap();
        run(r, &["add", ".gitignore"]);
        run(r, &["commit", "-q", "-m", "ignore"]);
        let p = |s: &str| r.join(s);
        assert!(!is_meaningful(r, &[p("target/debug/app"), p("build.log")]));
        assert!(is_meaningful(r, &[p("target/debug/app"), p("src/lib.rs")]));
        assert!(is_meaningful(r, &[p(".git/HEAD")]));
        assert!(!is_meaningful(r, &[p(".git/objects/aa/bb")]));
    }
}
