//! File contents for the image diff, external diff / merge tools and the
//! external terminal.

use crate::error::AppError;
use serde::Deserialize;
use std::io::Read;
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Largest file the image diff loads (the bytes travel to the webview).
pub const MAX_BLOB_BYTES: u64 = 25 * 1024 * 1024;

/// A file's bytes: from the working tree (`rev` None), the index (`rev`
/// "") or a commit. `None` when the file does not exist there.
pub fn read_file_bytes(
    repo: &Path,
    rev: Option<&str>,
    path: &str,
) -> Result<Option<Vec<u8>>, AppError> {
    let rel = Path::new(path);
    if path.is_empty()
        || rel.is_absolute()
        || rel.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(AppError::Other(format!("invalid path: {path}")));
    }
    let Some(rev) = rev else {
        let full = repo.join(rel);
        return match std::fs::metadata(&full) {
            Ok(m) if m.is_file() => {
                if m.len() > MAX_BLOB_BYTES {
                    return Err(AppError::Other("file-too-large".into()));
                }
                Ok(Some(std::fs::read(full)?))
            }
            _ => Ok(None),
        };
    };
    let spec = format!("{rev}:{path}");
    let size = git_output(repo, &["cat-file", "-s", &spec]);
    let Some(size) = size.and_then(|s| String::from_utf8_lossy(&s).trim().parse::<u64>().ok())
    else {
        return Ok(None);
    };
    if size > MAX_BLOB_BYTES {
        return Err(AppError::Other("file-too-large".into()));
    }
    Ok(git_output(repo, &["cat-file", "blob", &spec]))
}

fn git_output(repo: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// Which two versions of a file an external diff tool compares.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DiffTarget {
    /// What a commit did (against its first parent).
    Commit { commit: String },
    /// One commit against another.
    Compare { from: String, to: String },
    /// Index against HEAD.
    Staged,
    /// Working tree against the index.
    Unstaged,
}

/// The empty tree: what a root commit is compared with.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// Tools that need a command line git does not know. Names are prefixed so
/// they never shadow a tool git has built in.
const CUSTOM_TOOLS: &[(&str, &str, &str)] = &[(
    "gitferrum-vscode",
    r#"code --wait --new-window --diff "$LOCAL" "$REMOTE""#,
    r#"code --wait --new-window --merge "$REMOTE" "$LOCAL" "$BASE" "$MERGED""#,
)];

/// `-c` options that define `tool` when it is one of ours.
fn tool_config(tool: &str) -> Vec<String> {
    CUSTOM_TOOLS
        .iter()
        .find(|(name, ..)| *name == tool)
        .map(|(name, diff, merge)| {
            vec![
                "-c".into(),
                format!("difftool.{name}.cmd={diff}"),
                "-c".into(),
                format!("mergetool.{name}.cmd={merge}"),
                "-c".into(),
                format!("mergetool.{name}.trustExitCode=true"),
            ]
        })
        .unwrap_or_default()
}

fn configured(repo: &Path, key: &str) -> bool {
    git_output(repo, &["config", "--get", key]).is_some_and(|v| !v.trim_ascii().is_empty())
}

/// The tool to pass with `--tool`, or None to use git's configuration.
/// Without either, git would fall back to a terminal tool (vimdiff) that
/// cannot run without a terminal: refuse instead.
fn pick_tool(repo: &Path, tool: Option<&str>, merge: bool) -> Result<Option<String>, AppError> {
    if let Some(t) = tool.filter(|t| !t.is_empty()) {
        return Ok(Some(t.to_string()));
    }
    let has = if merge {
        configured(repo, "merge.tool")
    } else {
        configured(repo, "diff.tool") || configured(repo, "merge.tool")
    };
    if has {
        Ok(None)
    } else {
        Err(AppError::Other(
            if merge {
                "no-merge-tool"
            } else {
                "no-diff-tool"
            }
            .into(),
        ))
    }
}

/// Apps started from Finder get a bare PATH; add where tools usually live.
pub fn tool_path() -> String {
    let mut dirs: Vec<String> = std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let home = std::env::var("HOME").unwrap_or_default();
    for extra in [
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        format!("{home}/.local/bin"),
        format!("{home}/.npm-global/bin"),
        format!("{home}/.bun/bin"),
        format!("{home}/.volta/bin"),
        "/Applications/Visual Studio Code.app/Contents/Resources/app/bin".to_string(),
        "/Applications/Beyond Compare.app/Contents/MacOS".to_string(),
        "/Applications/p4merge.app/Contents/MacOS".to_string(),
    ] {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs.join(if cfg!(windows) { ";" } else { ":" })
}

fn tool_command(repo: &Path, tool: Option<&str>) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo)
        .env("PATH", tool_path())
        .args(tool.map(tool_config).unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    cmd
}

/// Arguments after `git difftool` for one file.
fn difftool_args(
    repo: &Path,
    target: &DiffTarget,
    path: &str,
    old_path: Option<&str>,
) -> Vec<String> {
    let mut args = vec!["difftool".to_string(), "-y".into()];
    match target {
        DiffTarget::Commit { commit } => {
            let parent = format!("{commit}^1");
            let has_parent = git_output(repo, &["rev-parse", "--verify", "-q", &parent]).is_some();
            args.push(if has_parent {
                parent
            } else {
                EMPTY_TREE.into()
            });
            args.push(commit.clone());
        }
        DiffTarget::Compare { from, to } => {
            args.push(from.clone());
            args.push(to.clone());
        }
        DiffTarget::Staged => args.push("--cached".into()),
        DiffTarget::Unstaged => {}
    }
    args.push("--".into());
    if let Some(old) = old_path.filter(|o| *o != path) {
        args.push(old.into());
    }
    args.push(path.into());
    args
}

/// Open one file's change in the external diff tool. Returns once the tool
/// is running (or failed to start); it is not waited for.
pub fn open_difftool(
    repo: &Path,
    target: &DiffTarget,
    path: &str,
    old_path: Option<&str>,
    tool: Option<&str>,
) -> Result<(), AppError> {
    if let DiffTarget::Compare { from, to } = target {
        if from.starts_with('-') || to.starts_with('-') {
            return Err(AppError::Other("Invalid revision".into()));
        }
    }
    let tool = pick_tool(repo, tool, false)?;
    let mut cmd = tool_command(repo, tool.as_deref());
    let mut args = difftool_args(repo, target, path, old_path);
    if let Some(t) = &tool {
        args.insert(2, format!("--tool={t}"));
    }
    cmd.args(args);
    spawn_detached(cmd)
}

/// Resolve one conflicted file in the external merge tool; waits for it.
/// Returns whether the file is resolved afterwards.
pub fn run_mergetool(repo: &Path, path: &str, tool: Option<&str>) -> Result<bool, AppError> {
    let tool = pick_tool(repo, tool, true)?;
    let mut cmd = tool_command(repo, tool.as_deref());
    // Its message is read below: in English, whatever the user's language.
    cmd.env("LC_ALL", "C").env("LANGUAGE", "C");
    cmd.args(["-c", "mergetool.keepBackup=false", "mergetool", "-y"]);
    if let Some(t) = &tool {
        cmd.arg(format!("--tool={t}"));
    }
    cmd.args(["--", path]);
    let out = cmd.output()?;
    let unmerged = git_output(
        repo,
        &["diff", "--name-only", "--diff-filter=U", "--", path],
    )
    .unwrap_or_default();
    let resolved = String::from_utf8_lossy(&unmerged).trim().is_empty();
    if !out.status.success() && !resolved {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        // "merge of x failed" is the user closing the tool without saving.
        if !err.is_empty() && !err.contains("failed") {
            return Err(AppError::Git(err));
        }
    }
    Ok(resolved)
}

/// Start `cmd` and give it a moment: an error in that time (tool not found)
/// is reported; after that it runs on its own.
fn spawn_detached(mut cmd: Command) -> Result<(), AppError> {
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1500) {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            let mut err = String::new();
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_string(&mut err);
            }
            return Err(AppError::Git(err.trim().to_string()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::spawn(move || {
        // Drain stderr so a chatty tool never blocks on a full pipe.
        if let Some(mut s) = child.stderr.take() {
            let _ = std::io::copy(&mut s, &mut std::io::sink());
        }
        let _ = child.wait();
    });
    Ok(())
}

/// Open the system terminal app in `dir`. `app` is the macOS application
/// name (Terminal, iTerm, Warp…) or the Linux / Windows program.
pub fn open_external_terminal(dir: &Path, app: Option<&str>) -> Result<(), AppError> {
    let app = app.filter(|a| !a.trim().is_empty());
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("open");
        cmd.args(["-a", app.unwrap_or("Terminal")]).arg(dir);
    } else if cfg!(windows) {
        cmd = Command::new("cmd");
        match app {
            Some(a) => cmd.args(["/C", "start", "", a]),
            None => cmd.args(["/C", "start", "", "cmd", "/K"]),
        };
        cmd.current_dir(dir);
    } else {
        let program = app
            .map(str::to_string)
            .or_else(|| std::env::var("TERMINAL").ok())
            .unwrap_or_else(|| "x-terminal-emulator".into());
        cmd = Command::new(program);
        cmd.current_dir(dir);
    }
    cmd.env("PATH", tool_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    spawn_detached(cmd)
}

/// A file of the working copy, checked to be inside it and to exist.
fn working_file(repo: &Path, path: &str) -> Result<std::path::PathBuf, AppError> {
    let rel = Path::new(path);
    if path.is_empty()
        || rel.is_absolute()
        || rel.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(AppError::Other(format!("invalid path: {path}")));
    }
    let full = repo.join(rel);
    if !full.exists() {
        return Err(AppError::Other("missing-file".into()));
    }
    Ok(full)
}

/// Open a working-copy file in `editor` (an app name on macOS, a program
/// elsewhere), or in the app the system uses for it.
pub fn open_in_editor(repo: &Path, path: &str, editor: Option<&str>) -> Result<(), AppError> {
    let full = working_file(repo, path)?;
    let editor = editor.map(str::trim).filter(|e| !e.is_empty());
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("open");
        if let Some(app) = editor {
            cmd.args(["-a", app]);
        }
        cmd.arg(&full);
    } else if cfg!(windows) {
        match editor {
            Some(app) => {
                cmd = Command::new(app);
                cmd.arg(&full);
            }
            None => {
                cmd = Command::new("cmd");
                cmd.args(["/C", "start", ""]).arg(&full);
            }
        }
    } else {
        cmd = Command::new(editor.unwrap_or("xdg-open"));
        cmd.arg(&full);
    }
    cmd.current_dir(repo)
        .env("PATH", tool_path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    spawn_detached(cmd)
}

/// Show a working-copy file (or the repository, for "") in the system's
/// file manager, selected where the system can.
pub fn reveal(repo: &Path, path: &str) -> Result<(), AppError> {
    let full = if path.is_empty() {
        repo.to_path_buf()
    } else {
        working_file(repo, path)?
    };
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("open");
        cmd.arg("-R").arg(&full);
    } else if cfg!(windows) {
        cmd = Command::new("explorer");
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(&full);
        cmd.arg(arg);
    } else {
        // No portable "select": open the folder holding it.
        let dir = if full.is_dir() {
            full.clone()
        } else {
            full.parent().unwrap_or(repo).to_path_buf()
        };
        cmd = Command::new("xdg-open");
        cmd.arg(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // explorer exits with 1 even when it worked.
    if cfg!(windows) {
        cmd.spawn()?;
        return Ok(());
    }
    spawn_detached(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(Command::new("git")
                .current_dir(dir.path())
                .args(args)
                .output()
                .unwrap()
                .status
                .success());
        };
        git(&["init", "-q"]);
        std::fs::write(dir.path().join("img.bin"), [0u8, 1, 2, 255]).unwrap();
        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "1",
        ]);
        std::fs::write(dir.path().join("img.bin"), [9u8, 9]).unwrap();
        dir
    }

    #[test]
    fn reads_each_side() {
        let r = repo();
        let p = r.path();
        assert_eq!(
            read_file_bytes(p, Some("HEAD"), "img.bin").unwrap(),
            Some(vec![0, 1, 2, 255])
        );
        assert_eq!(
            read_file_bytes(p, Some(""), "img.bin").unwrap(),
            Some(vec![0, 1, 2, 255])
        );
        assert_eq!(
            read_file_bytes(p, None, "img.bin").unwrap(),
            Some(vec![9, 9])
        );
        assert_eq!(
            read_file_bytes(p, Some("HEAD"), "missing.png").unwrap(),
            None
        );
        assert_eq!(read_file_bytes(p, None, "missing.png").unwrap(), None);
        assert_eq!(read_file_bytes(p, Some("HEAD~1"), "img.bin").unwrap(), None);
    }

    #[test]
    fn refuses_paths_outside_the_repo() {
        let r = repo();
        assert!(read_file_bytes(r.path(), None, "../etc/passwd").is_err());
        assert!(read_file_bytes(r.path(), None, "/etc/passwd").is_err());
    }

    #[test]
    fn difftool_arguments() {
        let r = repo();
        let p = r.path();
        let root = DiffTarget::Commit {
            commit: "HEAD".into(),
        };
        assert_eq!(
            difftool_args(p, &root, "img.bin", None),
            ["difftool", "-y", EMPTY_TREE, "HEAD", "--", "img.bin"]
        );
        assert_eq!(
            difftool_args(p, &DiffTarget::Staged, "new", Some("old")),
            ["difftool", "-y", "--cached", "--", "old", "new"]
        );
        assert_eq!(
            difftool_args(p, &DiffTarget::Unstaged, "a", Some("a")),
            ["difftool", "-y", "--", "a"]
        );
    }

    #[test]
    fn a_merge_tool_closed_without_saving_is_not_an_error() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        run(r, &["switch", "-q", "-c", "side"]);
        commit_file(r, "a.txt", "side\n", "side");
        run(r, &["switch", "-q", "main"]);
        commit_file(r, "a.txt", "main\n", "main");
        let _ = std::process::Command::new("git")
            .current_dir(r)
            .args(["merge", "side"])
            .output();
        run(r, &["config", "merge.tool", "quits"]);
        run(r, &["config", "mergetool.quits.cmd", "false"]);
        run(r, &["config", "mergetool.quits.trustExitCode", "true"]);

        // git says "merge of a.txt failed" (in the user's language unless
        // told otherwise): the file stays conflicted, no error.
        assert!(!run_mergetool(r, "a.txt", None).unwrap());

        run(
            r,
            &[
                "config",
                "mergetool.quits.cmd",
                "cp \"$REMOTE\" \"$MERGED\"",
            ],
        );
        assert!(run_mergetool(r, "a.txt", None).unwrap());
        assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "side\n");
    }

    #[test]
    fn needs_a_tool() {
        let r = repo();
        let p = r.path();
        // Only checkable when the developer has no tool configured globally.
        if !configured(p, "diff.tool") && !configured(p, "merge.tool") {
            let err = pick_tool(p, None, false).unwrap_err().to_string();
            assert_eq!(err, "no-diff-tool");
        }
        assert_eq!(
            pick_tool(p, Some("meld"), true).unwrap().as_deref(),
            Some("meld")
        );
        Command::new("git")
            .current_dir(p)
            .args(["config", "merge.tool", "kdiff3"])
            .output()
            .unwrap();
        // difftool falls back to merge.tool, like git does.
        assert_eq!(pick_tool(p, None, false).unwrap(), None);
    }

    #[test]
    fn vscode_preset_defines_its_commands() {
        let c = tool_config("gitferrum-vscode");
        assert!(c
            .iter()
            .any(|a| a.starts_with("difftool.gitferrum-vscode.cmd=code --wait")));
        assert!(tool_config("meld").is_empty());
    }

    #[test]
    fn opens_only_existing_files_inside_the_repository() {
        let dir = repo();
        for bad in ["", "../x", "/etc/hosts", "a/../../x"] {
            assert!(
                matches!(working_file(dir.path(), bad), Err(AppError::Other(m)) if m.starts_with("invalid path")),
                "{bad}"
            );
        }
        assert!(
            matches!(working_file(dir.path(), "gone.txt"), Err(AppError::Other(m)) if m == "missing-file")
        );
        assert_eq!(
            working_file(dir.path(), "img.bin").unwrap(),
            dir.path().join("img.bin")
        );
        assert!(open_in_editor(dir.path(), "gone.txt", None).is_err());
        assert!(reveal(dir.path(), "../x").is_err());
    }
}
