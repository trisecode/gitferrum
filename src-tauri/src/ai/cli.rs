//! Assistants used through their own command-line tools, signed in with the
//! user's subscription: Claude Code (`claude`), OpenAI Codex (`codex`) and
//! Google's Antigravity CLI (`agy`). Nothing is stored by the app: each tool keeps its
//! own sign-in.
//!
//! They run without tools that act, in an empty temporary folder, with the
//! prompt on stdin: they see only what the prompt holds.

use super::anthropic::{interpret, Event};
use super::{ai_err, Task};
use crate::error::AppError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CliKind {
    Claude,
    Codex,
    Antigravity,
}

impl CliKind {
    pub const ALL: [CliKind; 3] = [CliKind::Claude, CliKind::Codex, CliKind::Antigravity];

    /// The id the app uses (as serialized).
    fn id(self) -> &'static str {
        match self {
            CliKind::Claude => "claude",
            CliKind::Codex => "codex",
            CliKind::Antigravity => "antigravity",
        }
    }

    fn binary(self) -> &'static str {
        match self {
            CliKind::Claude => "claude",
            CliKind::Codex => "codex",
            CliKind::Antigravity => "agy",
        }
    }

    fn name(self) -> &'static str {
        match self {
            CliKind::Claude => "Claude Code",
            CliKind::Codex => "Codex",
            CliKind::Antigravity => "Antigravity CLI",
        }
    }
}

/// Where a tool is: the path set in Settings, or found on the PATH (plus
/// the usual install folders, which an app started from Finder lacks).
pub fn resolve(kind: CliKind, path: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = path.map(str::trim).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let sep = if cfg!(windows) { ';' } else { ':' };
    let names: &[&str] = if cfg!(windows) {
        &[".cmd", ".exe", ""]
    } else {
        &[""]
    };
    search_path()
        .split(sep)
        .filter(|d| !d.is_empty())
        .flat_map(|d| {
            names
                .iter()
                .map(move |ext| Path::new(d).join(format!("{}{ext}", kind.binary())))
        })
        .find(|p| p.is_file())
}

fn search_path() -> String {
    crate::git::tools::tool_path()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CliInfo {
    pub cli: CliKind,
    pub path: Option<String>,
    pub version: Option<String>,
}

/// Which tools are installed, with their versions.
pub async fn detect(paths: &std::collections::HashMap<String, String>) -> Vec<CliInfo> {
    let mut out = Vec::new();
    for kind in CliKind::ALL {
        let custom = paths.get(kind.id()).map(String::as_str);
        let Some(bin) = resolve(kind, custom) else {
            out.push(CliInfo {
                cli: kind,
                path: None,
                version: None,
            });
            continue;
        };
        let version = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            Command::new(&bin)
                .arg("--version")
                .env("PATH", search_path())
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim().to_string())
        });
        out.push(CliInfo {
            cli: kind,
            path: Some(bin.display().to_string()),
            version,
        });
    }
    out
}

fn args(kind: CliKind, model: Option<&str>, system: &str, last_message: &Path) -> Vec<String> {
    let mut a: Vec<String> = match kind {
        CliKind::Claude => [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            // No built-in tools and no MCP servers: answer from the prompt.
            "--tools",
            "",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--system-prompt",
            system,
        ]
        .map(str::to_string)
        .to_vec(),
        CliKind::Codex => [
            "exec",
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "--output-last-message",
        ]
        .map(str::to_string)
        .into_iter()
        .chain([last_message.display().to_string()])
        .collect(),
        // The prompt comes as one NDJSON message on stdin; terminal
        // restrictions on, and in headless mode any tool that needs
        // approval is refused.
        CliKind::Antigravity => [
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--sandbox",
            "--disable-slash-commands",
        ]
        .map(str::to_string)
        .to_vec(),
    };
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        a.push(
            if kind == CliKind::Codex {
                "-m"
            } else {
                "--model"
            }
            .into(),
        );
        a.push(m.into());
    }
    if kind == CliKind::Antigravity {
        // Print mode; the prompt itself is on stdin.
        a.extend(["-p".into(), String::new()]);
    }
    if kind == CliKind::Codex {
        // The prompt comes from stdin.
        a.push("-".into());
    }
    a
}

fn stdin_text(kind: CliKind, task: &Task) -> String {
    match kind {
        // Claude Code takes the system prompt as a flag.
        CliKind::Claude => task.prompt.clone(),
        CliKind::Antigravity => {
            let content = format!("{}\n\n{}", task.system, task.prompt);
            format!(
                "{}\n",
                serde_json::json!({ "event": "user", "message": { "content": content } })
            )
        }
        CliKind::Codex => format!("{}\n\n{}", task.system, task.prompt),
    }
}

/// An empty folder to run in, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "gitferrum-ai-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tail(s: &str, n: usize) -> String {
    let s = s.trim();
    let start = s.char_indices().rev().nth(n).map(|(i, _)| i).unwrap_or(0);
    s[start..].to_string()
}

/// How long a CLI may stay silent (nothing on stdout or stderr) before it
/// counts as stuck: typically waiting for a sign-in that never comes.
const IDLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(180);

pub(super) async fn run(
    kind: CliKind,
    model: Option<&str>,
    path: Option<&str>,
    task: &Task,
    cancel: &Notify,
    on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    run_with_limit(kind, model, path, task, cancel, on_text, IDLE_LIMIT).await
}

async fn run_with_limit(
    kind: CliKind,
    model: Option<&str>,
    path: Option<&str>,
    task: &Task,
    cancel: &Notify,
    mut on_text: impl FnMut(&str),
    idle: std::time::Duration,
) -> Result<String, AppError> {
    let bin = resolve(kind, path).ok_or_else(|| ai_err("ai-cli-missing", kind.name()))?;
    let scratch = Scratch::new()?;
    let last_message = scratch.0.join("last-message.txt");
    let mut child = Command::new(&bin)
        .args(args(kind, model, &task.system, &last_message))
        .current_dir(&scratch.0)
        .env("PATH", search_path())
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => ai_err("ai-cli-missing", kind.name()),
            _ => AppError::Io(e),
        })?;

    let mut stdin = child.stdin.take().expect("piped stdin");
    let input = stdin_text(kind, task);
    // Written concurrently: a large prompt must not block on a full pipe.
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(input.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
    let mut stderr = child.stderr.take().expect("piped stderr");
    // Output on stderr (progress, logs) also shows the CLI is alive.
    let alive = std::sync::Arc::new(Notify::new());
    let err_alive = alive.clone();
    let err_reader = tokio::spawn(async move {
        let mut all = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = stderr.read(&mut buf).await {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n]);
            err_alive.notify_one();
        }
        String::from_utf8_lossy(&all).to_string()
    });

    let mut lines = BufReader::new(child.stdout.take().expect("piped stdout")).lines();
    let mut text = String::new();
    let mut result: Option<Result<String, String>> = None;
    let mut stop: Option<String> = None;
    loop {
        let line = tokio::select! {
            l = lines.next_line() => l?,
            _ = cancel.notified() => {
                let _ = child.kill().await;
                return Err(ai_err("cancelled", "Cancelled"));
            }
            _ = alive.notified() => continue,
            _ = tokio::time::sleep(idle) => {
                let _ = child.kill().await;
                return Err(ai_err(
                    "ai-cli-timeout",
                    format!("{}:{}", kind.id(), idle.as_secs()),
                ));
            }
        };
        let Some(line) = line else { break };
        if kind == CliKind::Claude {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            match v["type"].as_str() {
                Some("stream_event") => match interpret(&v["event"]) {
                    Some(Event::Text(t)) => {
                        on_text(&t);
                        text += &t;
                    }
                    Some(Event::Stop(s)) => stop = Some(s),
                    Some(Event::Error(e)) => return Err(ai_err("ai-error", e)),
                    None => {}
                },
                Some("result") => {
                    let r = v["result"].as_str().unwrap_or_default().to_string();
                    result = Some(if v["is_error"] == true { Err(r) } else { Ok(r) });
                }
                _ => {}
            }
        } else if kind == CliKind::Antigravity {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            match v["event"].as_str() {
                Some("step_update") => {
                    let step = &v["step_update"];
                    if step["step_type"] == "agent_response" {
                        if let Some(t) = step["text_delta"].as_str().filter(|t| !t.is_empty()) {
                            on_text(t);
                            text += t;
                        }
                    }
                }
                Some("result") => {
                    let r = &v["result"];
                    result = Some(if r["status"] == "SUCCESS" {
                        Ok(r["response"].as_str().unwrap_or_default().to_string())
                    } else {
                        Err(r["error"]
                            .as_str()
                            .filter(|e| !e.is_empty())
                            .or(r["status"].as_str())
                            .unwrap_or("failed")
                            .to_string())
                    });
                }
                _ => {}
            }
        } else {
            let piece = format!("{line}\n");
            on_text(&piece);
            text += &piece;
        }
    }
    let status = child.wait().await?;
    let _ = writer.await;
    let err = err_reader.await.unwrap_or_default();

    match result {
        Some(Err(msg)) => return Err(ai_err("ai-cli-failed", format!("{}: {msg}", kind.name()))),
        Some(Ok(r)) if !r.trim().is_empty() => text = r,
        _ => {}
    }
    if !status.success() {
        let detail = tail(if err.trim().is_empty() { &text } else { &err }, 600);
        return Err(ai_err(
            "ai-cli-failed",
            format!("{} ({status}): {detail}", kind.name()),
        ));
    }
    // Codex also writes just its final message to a file: progress lines
    // that reached stdout are not part of it.
    if let Ok(last) = std::fs::read_to_string(&last_message) {
        if !last.trim().is_empty() {
            text = last;
        }
    }
    super::anthropic::finish(stop.as_deref(), text)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn task() -> Task {
        Task {
            system: "SYS".into(),
            prompt: "PROMPT".into(),
            short: true,
        }
    }

    fn fake(dir: &Path, name: &str, script: &str) -> String {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{script}")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.display().to_string()
    }

    #[test]
    fn builds_arguments_without_tools() {
        let a = args(CliKind::Claude, Some("sonnet"), "S", Path::new("/x"));
        assert!(a.windows(2).any(|w| w == ["--tools", ""]));
        assert!(a.windows(2).any(|w| w == ["--system-prompt", "S"]));
        assert!(a.ends_with(&["--model".into(), "sonnet".into()]));
        let a = args(CliKind::Codex, None, "S", Path::new("/x/last"));
        assert_eq!(a.last().unwrap(), "-");
        assert!(a.windows(2).any(|w| w == ["--sandbox", "read-only"]));
        assert!(a
            .windows(2)
            .any(|w| w == ["--output-last-message", "/x/last"]));
        let a = args(
            CliKind::Antigravity,
            Some("gemini-4-neon-high"),
            "S",
            Path::new("/x"),
        );
        assert!(a.windows(2).any(|w| w == ["--input-format", "stream-json"]));
        assert!(a.windows(2).any(|w| w == ["--model", "gemini-4-neon-high"]));
        // -p takes a value: an empty one, last, so it can't swallow a flag.
        assert!(a.ends_with(&["-p".into(), String::new()]));
        let line: serde_json::Value =
            serde_json::from_str(stdin_text(CliKind::Antigravity, &task()).trim()).unwrap();
        assert_eq!(line["event"], "user");
        assert_eq!(line["message"]["content"], "SYS\n\nPROMPT");
        assert_eq!(stdin_text(CliKind::Codex, &task()), "SYS\n\nPROMPT");
        assert_eq!(stdin_text(CliKind::Claude, &task()), "PROMPT");
    }

    #[tokio::test]
    async fn streams_claude_code_events() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("stdin.txt");
        let script = format!(
            r#"cat > "{}"
echo '{{"type":"system","subtype":"init"}}'
echo '{{"type":"stream_event","event":{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"fix: "}}}}}}'
echo '{{"type":"stream_event","event":{{"type":"content_block_delta","index":0,"delta":{{"type":"text_delta","text":"typo"}}}}}}'
echo '{{"type":"result","subtype":"success","is_error":false,"result":"fix: typo"}}'
"#,
            log.display()
        );
        let bin = fake(dir.path(), "claude", &script);
        let mut pieces = Vec::new();
        let text = run(
            CliKind::Claude,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |t| pieces.push(t.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(text, "fix: typo");
        assert_eq!(pieces, ["fix: ", "typo"]);
        assert_eq!(std::fs::read_to_string(log).unwrap(), "PROMPT");
    }

    #[tokio::test]
    async fn reports_sign_in_errors_and_missing_tools() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake(
            dir.path(),
            "claude",
            "cat >/dev/null\necho '{\"type\":\"result\",\"is_error\":true,\"result\":\"Not logged in\"}'\nexit 1\n",
        );
        let err = run(
            CliKind::Claude,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.to_string(), "ai-cli-failed: Claude Code: Not logged in");

        let err = run(
            CliKind::Antigravity,
            None,
            Some("/nonexistent/agy"),
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.to_string(), "ai-cli-missing: Antigravity CLI");
    }

    #[tokio::test]
    async fn streams_antigravity_events() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("stdin.txt");
        // Lines as agy 1.5 prints them.
        let script = format!(
            r#"cat > "{}"
printf '%s\n' '{{"event":"init","conversation_id":"c","init":{{"cwd":"/tmp","permission_mode":"request-review"}}}}'
printf '%s\n' '{{"event":"step_update","step_update":{{"step_index":0,"state":"DONE","step_type":"user_input"}}}}'
printf '%s\n' '{{"event":"step_update","step_update":{{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"fix: typo"}}}}'
printf '%s\n' '{{"event":"step_update","step_update":{{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"\n"}}}}'
printf '%s\n' '{{"event":"result","result":{{"status":"SUCCESS","response":"fix: typo\n","num_turns":1}}}}'
"#,
            log.display()
        );
        let bin = fake(dir.path(), "agy", &script);
        let mut pieces = Vec::new();
        let text = run(
            CliKind::Antigravity,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |t| pieces.push(t.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(text.trim(), "fix: typo");
        assert_eq!(pieces, ["fix: typo", "\n"]);
        let sent: serde_json::Value =
            serde_json::from_str(std::fs::read_to_string(log).unwrap().trim()).unwrap();
        assert_eq!(sent["message"]["content"], "SYS\n\nPROMPT");

        let bin = fake(
            dir.path(),
            "agy2",
            "cat >/dev/null\nprintf '%s\\n' '{\"event\":\"result\",\"result\":{\"status\":\"ERROR\",\"response\":\"\",\"error\":\"authentication required\"}}'\nexit 1\n",
        );
        let err = run(
            CliKind::Antigravity,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "ai-cli-failed: Antigravity CLI: authentication required"
        );
    }

    #[tokio::test]
    async fn reads_codex_final_message_file() {
        let dir = tempfile::tempdir().unwrap();
        // Writes the file named after --output-last-message; noise on stdout.
        let script = r#"cat >/dev/null
while [ $# -gt 0 ]; do
  if [ "$1" = "--output-last-message" ]; then out="$2"; fi
  shift
done
echo "thinking..."
printf 'feat: final\n' > "$out"
"#;
        let bin = fake(dir.path(), "codex", script);
        let text = run(
            CliKind::Codex,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(text.trim(), "feat: final");
    }

    #[tokio::test]
    async fn cancels_a_running_tool() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake(dir.path(), "agy", "cat >/dev/null\necho start\nsleep 30\n");
        let cancel = std::sync::Arc::new(Notify::new());
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            c.notify_one();
        });
        let started = std::time::Instant::now();
        let err = run(
            CliKind::Antigravity,
            None,
            Some(&bin),
            &task(),
            &cancel,
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(err.to_string().starts_with("cancelled"));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[tokio::test]
    async fn gives_up_on_a_cli_that_stays_silent() {
        let dir = tempfile::tempdir().unwrap();
        // Like a CLI waiting for a sign-in: it never answers.
        let bin = fake(dir.path(), "agy", "cat > /dev/null\nsleep 30\n");
        let started = std::time::Instant::now();
        let err = run_with_limit(
            CliKind::Antigravity,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |_| {},
            std::time::Duration::from_millis(500),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(err.starts_with("ai-cli-timeout: antigravity:"), "{err}");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));

        // Output on stderr keeps a slow CLI going.
        let bin = fake(
            dir.path(),
            "codex",
            "cat > /dev/null\nfor i in 1 2 3 4; do echo working >&2; sleep 0.3; done\nprintf '%s\\n' done\n",
        );
        let text = run_with_limit(
            CliKind::Codex,
            None,
            Some(&bin),
            &task(),
            &Notify::new(),
            |_| {},
            std::time::Duration::from_millis(700),
        )
        .await
        .unwrap();
        assert_eq!(text.trim(), "done");
    }

    #[tokio::test]
    async fn detects_installed_tools() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake(dir.path(), "codex", "echo 'codex-cli 1.2.3'\n");
        let paths = [("codex".to_string(), bin.clone())].into_iter().collect();
        let found = detect(&paths).await;
        let codex = found.iter().find(|c| c.cli == CliKind::Codex).unwrap();
        assert_eq!(codex.path.as_deref(), Some(bin.as_str()));
        assert_eq!(codex.version.as_deref(), Some("codex-cli 1.2.3"));
    }

    /// Calls the real CLI on the user's own subscription. Run with
    /// `GF_REAL_CLI=claude cargo test real_cli -- --ignored --nocapture`
    /// (or codex / antigravity).
    #[tokio::test]
    #[ignore]
    async fn real_cli_answers_and_writes_a_commit_message() {
        let kind = match std::env::var("GF_REAL_CLI").as_deref() {
            Ok("codex") => CliKind::Codex,
            Ok("antigravity") => CliKind::Antigravity,
            Ok("claude") => CliKind::Claude,
            _ => return,
        };
        let mut streamed = String::new();
        let ok = run(
            kind,
            None,
            None,
            &crate::ai::test_task(),
            &Notify::new(),
            |t| streamed.push_str(t),
        )
        .await
        .unwrap();
        eprintln!("test reply: {ok:?} (streamed {streamed:?})");
        assert!(ok.to_uppercase().contains("OK"));

        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "user.email", "t@example.com"]);
        std::fs::write(
            dir.path().join("greet.py"),
            "def greet():\n    print('hi')\n",
        )
        .unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "feat: add greet"]);
        std::fs::write(
            dir.path().join("greet.py"),
            "def greet(name):\n    print(f'hi {name}')\n",
        )
        .unwrap();
        git(&["add", "."]);
        let task = crate::ai::commit_task(dir.path(), &Default::default()).unwrap();
        let msg = run(kind, None, None, &task, &Notify::new(), |_| {})
            .await
            .unwrap();
        let msg = crate::ai::clean_message(&msg);
        eprintln!("commit message:\n{msg}");
        assert!(!msg.trim().is_empty());
        assert!(msg.lines().next().unwrap().chars().count() <= 100);

        // A conflict: one side adds a parameter, the other a docstring.
        git(&["commit", "-qm", "feat: greet by name"]);
        git(&["branch", "named"]);
        git(&["checkout", "-qb", "docs", "HEAD~1"]);
        std::fs::write(
            dir.path().join("greet.py"),
            "def greet():\n    \"\"\"Say hi.\"\"\"\n    print('hi')\n",
        )
        .unwrap();
        git(&["commit", "-qam", "docs: describe greet"]);
        let merged = std::process::Command::new("git")
            .args(["merge", "-q", "named"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(!merged.status.success());
        let file = crate::git::conflict::get_conflict(dir.path(), "greet.py").unwrap();
        let blocks: Vec<usize> = (0..file
            .segments
            .iter()
            .filter(|s| matches!(s, crate::git::conflict::ConflictSegment::Conflict { .. }))
            .count())
            .collect();
        let task =
            crate::ai::conflict::task(dir.path(), "greet.py", &blocks, Some("es"), false).unwrap();
        let reply = run(kind, None, None, &task, &Notify::new(), |_| {})
            .await
            .unwrap();
        let proposals = crate::ai::conflict::parse(&reply, &blocks).unwrap();
        eprintln!("conflict proposals: {proposals:#?}");
        assert_eq!(proposals.len(), blocks.len());
        let text = proposals
            .iter()
            .flat_map(|p| p.lines.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("name"), "{text}");

        // A pull request for the branch with the name change.
        git(&["merge", "--abort"]);
        git(&["checkout", "-q", "named"]);
        let task = crate::ai::pr::task(
            dir.path(),
            &crate::ai::pr::PrOptions {
                remote: "origin",
                base: "docs",
                hint: None,
                language: Some("es"),
                allow_large: false,
            },
        )
        .unwrap();
        let pr = run(kind, None, None, &task, &Notify::new(), |_| {})
            .await
            .unwrap();
        let pr = crate::ai::clean_message(&pr);
        eprintln!("pull request:\n{pr}");
        let title = pr.lines().next().unwrap();
        assert!(!title.is_empty() && title.chars().count() <= 100);
        assert!(pr.lines().count() > 2);

        // A review of a change with a committed key and a leftover print.
        std::fs::write(
            dir.path().join("greet.py"),
            "API_KEY = 'sk-live-4f9a8b7c6d5e'\n\ndef greet(name):\n    print('DEBUG', name)\n    print(f'hi {name}')\n",
        )
        .unwrap();
        let task =
            crate::ai::review::task(dir.path(), &["greet.py".into()], Some("es"), false).unwrap();
        let reply = run(kind, None, None, &task, &Notify::new(), |_| {})
            .await
            .unwrap();
        let findings = crate::ai::review::parse(&reply).unwrap();
        eprintln!("review: {findings:#?}");
        assert!(!findings.is_empty());
        assert_eq!(findings[0].severity, crate::ai::review::Severity::High);

        // One message for a commit and a "wip" fixup squashed into it.
        std::fs::write(
            dir.path().join("greet.py"),
            "def greet(name):\n    print(f'hi {name}')\n\ndef bye(name):\n    print(f'bye {nme}')\n",
        )
        .unwrap();
        git(&["commit", "-qam", "feat: add bye"]);
        std::fs::write(
            dir.path().join("greet.py"),
            "def greet(name):\n    print(f'hi {name}')\n\ndef bye(name):\n    print(f'bye {name}')\n",
        )
        .unwrap();
        git(&["commit", "-qam", "wip"]);
        let out = std::process::Command::new("git")
            .args(["log", "--reverse", "--format=%H", "-2"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let oids: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        let task = crate::ai::squash::task(dir.path(), &oids, None, false).unwrap();
        let msg = run(kind, None, None, &task, &Notify::new(), |_| {})
            .await
            .unwrap();
        let msg = crate::ai::clean_message(&msg);
        eprintln!("squash message:\n{msg}");
        let first = msg.lines().next().unwrap().to_lowercase();
        assert!(first.contains("bye") && !first.contains("wip"), "{msg}");
    }
}
