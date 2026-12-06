//! AI assistance: a commit message for the staged changes, and an
//! explanation of a commit. Three kinds of provider:
//!
//! - the Anthropic API, with an API key ([`anthropic`]);
//! - a subscription, through the provider's own CLI: Claude Code, Codex,
//!   Antigravity CLI ([`cli`]);
//! - any OpenAI-compatible API the user adds: OpenAI, OpenRouter, Groq,
//!   Ollama, LM Studio… ([`openai`]).
//!
//! Replies stream to the webview as "ai-delta" events `{id, text}` while
//! the command waits for the whole text. API keys are kept in the user's
//! git credential store (the system keychain with the usual helpers).

pub mod anthropic;
pub mod cli;
pub mod conflict;
pub mod openai;
pub mod pr;
pub mod review;
pub mod squash;
mod sse;

use crate::error::AppError;
use crate::git::forge::credential;
use crate::git::operation::{git_ok, stderr_or};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::Notify;

/// Diffs above this are refused, not cut: a message written from part of
/// the change would be wrong without saying so.
const MAX_INPUT_BYTES: usize = 1_500_000;

pub(crate) fn ai_err(code: &'static str, detail: impl Into<String>) -> AppError {
    AppError::Network {
        code,
        detail: detail.into(),
    }
}

// ─── Providers ───

/// The provider a request goes to, as Settings describes it.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Provider {
    Anthropic {
        model: Option<String>,
    },
    Cli {
        cli: cli::CliKind,
        model: Option<String>,
        path: Option<String>,
    },
    Openai {
        /// Names the provider's key in the credential store.
        id: String,
        #[serde(rename = "baseUrl")]
        base_url: String,
        model: String,
    },
}

/// What to ask: instructions, the material, and whether the answer is short
/// (a commit message) or long (an explanation).
pub struct Task {
    pub system: String,
    pub prompt: String,
    pub short: bool,
}

// ─── Keys ───

/// Where a key is kept: an API's URL, and a user name of ours.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct KeySlot {
    pub url: String,
    pub user: String,
}

const ANTHROPIC_USER: &str = "api-key";
const CUSTOM_PREFIX: &str = "gitferrum-ai-";

impl KeySlot {
    pub fn anthropic() -> Self {
        KeySlot {
            url: "https://api.anthropic.com".into(),
            user: ANTHROPIC_USER.into(),
        }
    }

    pub fn custom(id: &str, base_url: &str) -> Self {
        KeySlot {
            url: base_url.into(),
            user: format!("{CUSTOM_PREFIX}{id}"),
        }
    }

    fn is_anthropic(&self) -> bool {
        *self == KeySlot::anthropic()
    }

    /// The `git credential` query. Only our own user names: a slot can
    /// never read the credentials git keeps for anything else.
    fn query(&self) -> Result<String, AppError> {
        let url = reqwest::Url::parse(self.url.trim())
            .map_err(|_| AppError::Other(format!("Invalid URL: {}", self.url)))?;
        let host = url
            .host_str()
            .ok_or_else(|| AppError::Other(format!("Invalid URL: {}", self.url)))?;
        let host = match url.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.to_string(),
        };
        let ours = self.is_anthropic()
            || (self.user.starts_with(CUSTOM_PREFIX)
                && self.user.len() > CUSTOM_PREFIX.len()
                && self
                    .user
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        if !ours {
            return Err(AppError::Other("Invalid key slot".into()));
        }
        Ok(format!(
            "protocol={}\nhost={host}\nusername={}\n",
            url.scheme(),
            self.user
        ))
    }

    fn stored(&self) -> Option<String> {
        #[cfg(feature = "e2e")]
        if self.is_anthropic() {
            if let Ok(key) = std::env::var("GITFERRUM_AI_KEY") {
                return Some(key);
            }
        }
        let out = credential("fill", &format!("{}\n", self.query().ok()?))?;
        out.lines()
            .find_map(|l| l.strip_prefix("password="))
            .map(str::to_string)
            .filter(|k| !k.is_empty())
    }

    fn env(&self) -> Option<String> {
        if !self.is_anthropic() {
            return None;
        }
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
    }

    fn key(&self) -> Option<String> {
        self.stored().or_else(|| self.env())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct KeyStatus {
    pub configured: bool,
    /// "store" (credential store) or "env" (ANTHROPIC_API_KEY).
    pub source: Option<&'static str>,
}

pub fn key_status(slot: &KeySlot) -> KeyStatus {
    let source = if slot.stored().is_some() {
        Some("store")
    } else if slot.env().is_some() {
        Some("env")
    } else {
        None
    };
    KeyStatus {
        configured: source.is_some(),
        source,
    }
}

pub fn set_key(slot: &KeySlot, key: &str) -> Result<(), AppError> {
    let key = key.trim();
    if key.is_empty() || key.contains(['\n', '\r']) {
        return Err(AppError::Other("Invalid API key".into()));
    }
    let query = slot.query()?;
    let _ = credential("reject", &format!("{query}\n"));
    let _ = credential("approve", &format!("{query}password={key}\n\n"));
    // Without a credential helper git keeps nothing: say so.
    if slot.stored().as_deref() != Some(key) {
        return Err(ai_err(
            "no-credential-helper",
            "git has no credential helper to keep the key (git config credential.helper)",
        ));
    }
    Ok(())
}

pub fn clear_key(slot: &KeySlot) -> Result<(), AppError> {
    let query = slot.query()?;
    let _ = credential("reject", &format!("{query}\n"));
    Ok(())
}

// ─── Prompts ───

const COMMIT_SYSTEM: &str = "You write git commit messages for changes a developer has staged. \
Reply with the commit message only: no preamble, no quotes, no code fences. \
The first line is a summary in the imperative mood of at most 72 characters. \
When the change needs explaining, add a blank line and a short body, wrapped at 72 columns, \
that says what changed and why; do not list every file.";

/// The commit-message instructions; `language` (a code such as "es")
/// overrides the language the recent commits use.
fn commit_system(language: Option<&str>) -> String {
    match language.and_then(language_name) {
        Some(name) => format!(
            "{COMMIT_SYSTEM} Follow the conventions the repository's recent commit messages show \
(prefixes such as Conventional Commits, capitalization), but write the message in {name}, \
whatever language they use."
        ),
        None => format!(
            "{COMMIT_SYSTEM} Follow the conventions the repository's recent commit messages show \
(prefixes such as Conventional Commits, language, capitalization)."
        ),
    }
}

fn explain_system(language: &str) -> String {
    format!(
        "You explain a git commit to a developer reading a repository's history. \
Say what the commit changes and the likely reason, then point out what a reviewer should notice: \
behaviour changes, risky edits, missing tests. Be concise, in short Markdown paragraphs and lists, \
without restating the diff line by line. Write in {language}."
    )
}

fn language_name(locale: &str) -> Option<&'static str> {
    Some(match locale.split(['-', '_']).next().unwrap_or("") {
        "en" => "English",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        _ => return None,
    })
}

/// Past this much, the user is asked before the diff is sent (about 30k
/// tokens: a big share of a subscription's limits, or of an API bill).
const WARN_INPUT_BYTES: usize = 120_000;

/// Refuses what no model takes; asks about what is merely large
/// ("ai-diff-large: <bytes>") unless `allow_large`.
fn check_size(text: &str, allow_large: bool) -> Result<(), AppError> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(ai_err(
            "ai-diff-too-large",
            format!("{} KB of changes", text.len() / 1024),
        ));
    }
    if text.len() > WARN_INPUT_BYTES && !allow_large {
        return Err(ai_err("ai-diff-large", text.len().to_string()));
    }
    Ok(())
}

const DIFF_ARGS: &[&str] = &["--no-color", "--no-ext-diff", "--find-renames"];

/// Git with an optional index file in place of the repository's own.
fn git_index(repo: &Path, index: Option<&Path>, args: &[&str]) -> Result<String, AppError> {
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(repo)
        .args(args)
        .env("GIT_EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(i) = index {
        cmd.env("GIT_INDEX_FILE", i);
    }
    let out = cmd.output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(AppError::Git(stderr_or(&out, "git failed")))
    }
}

/// A copy of the index with `paths` added too, removed when dropped: what
/// a commit would hold once those files are staged, without staging them.
struct TempIndex(std::path::PathBuf);

impl TempIndex {
    fn new(repo: &Path, paths: &[String]) -> Result<Self, AppError> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let base = std::env::temp_dir().join(format!(
            "gitferrum-index-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let tmp = TempIndex(base.with_extension("idx"));
        let real = repo.join(git_ok(repo, &["rev-parse", "--git-path", "index"])?.trim());
        if real.is_file() {
            std::fs::copy(&real, &tmp.0)?;
        }
        // Paths go through a file: there may be more than a command line holds.
        let list = base.with_extension("paths");
        let mut nul = Vec::new();
        for p in paths {
            nul.extend_from_slice(p.as_bytes());
            nul.push(0);
        }
        std::fs::write(&list, nul)?;
        let spec = format!("--pathspec-from-file={}", list.display());
        let added = git_index(
            repo,
            Some(&tmp.0),
            &["add", "-A", &spec, "--pathspec-file-nul"],
        );
        let _ = std::fs::remove_file(&list);
        added?;
        Ok(tmp)
    }
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What the next commit holds: the staged changes plus `paths` (files the
/// commit will stage), as a stat and a diff, without staging anything.
pub(crate) fn pending_diff(
    repo: &Path,
    paths: &[String],
    allow_large: bool,
) -> Result<(String, String), AppError> {
    let tmp = if paths.is_empty() {
        None
    } else {
        Some(TempIndex::new(repo, paths)?)
    };
    let index = tmp.as_ref().map(|t| t.0.as_path());
    let mut args = vec!["diff", "--cached"];
    args.extend(DIFF_ARGS);
    let mut stat_args = args.clone();
    stat_args.push("--stat");
    let stat = git_index(repo, index, &stat_args)?;
    if stat.trim().is_empty() {
        return Err(ai_err("ai-nothing-staged", "Nothing to commit"));
    }
    let diff = git_index(repo, index, &args)?;
    drop(tmp);
    check_size(&diff, allow_large)?;
    Ok((stat, diff))
}

/// The material for a commit message: branch, recent subjects (for the
/// style) and the diff to commit. That is the staged changes, plus
/// `paths` (files the commit will stage) when given.
pub fn commit_message_prompt(
    repo: &Path,
    hint: Option<&str>,
    paths: &[String],
    allow_large: bool,
) -> Result<String, AppError> {
    let (stat, diff) = pending_diff(repo, paths, allow_large)?;
    let branch = git_ok(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    // An unborn branch has no log.
    let recent =
        git_ok(repo, &["log", "-n", "10", "--no-merges", "--format=%s"]).unwrap_or_default();

    let mut prompt = format!("<branch>{}</branch>\n", branch.trim());
    if !recent.trim().is_empty() {
        prompt += &format!("<recent_commit_subjects>\n{recent}</recent_commit_subjects>\n");
    }
    prompt +=
        &format!("<staged_files>\n{stat}</staged_files>\n<staged_diff>\n{diff}</staged_diff>\n");
    if let Some(h) = hint.map(str::trim).filter(|h| !h.is_empty()) {
        prompt += &format!("<developer_note>{h}</developer_note>\n");
    }
    prompt += "Write the commit message for these staged changes.";
    Ok(prompt)
}

pub fn explain_prompt(repo: &Path, oid: &str, allow_large: bool) -> Result<String, AppError> {
    if oid.starts_with('-') {
        return Err(AppError::Other("Invalid commit".into()));
    }
    let mut args = vec!["show", "--stat", "--patch", "--format=fuller"];
    args.extend(DIFF_ARGS);
    args.push(oid);
    args.push("--");
    let show = git_ok(repo, &args)?;
    check_size(&show, allow_large)?;
    Ok(format!("<commit>\n{show}</commit>\nExplain this commit."))
}

/// What the commit-message request needs besides the repository.
#[derive(Default)]
pub struct CommitOptions<'a> {
    pub hint: Option<&'a str>,
    /// Files the commit will stage besides the staged ones.
    pub paths: &'a [String],
    /// A language code; `None` follows the recent commits.
    pub language: Option<&'a str>,
    pub allow_large: bool,
}

pub fn commit_task(repo: &Path, o: &CommitOptions) -> Result<Task, AppError> {
    Ok(Task {
        system: commit_system(o.language),
        prompt: commit_message_prompt(repo, o.hint, o.paths, o.allow_large)?,
        short: true,
    })
}

pub fn explain_task(
    repo: &Path,
    oid: &str,
    locale: Option<&str>,
    allow_large: bool,
) -> Result<Task, AppError> {
    let language = locale.and_then(language_name).unwrap_or("English");
    Ok(Task {
        system: explain_system(language),
        prompt: explain_prompt(repo, oid, allow_large)?,
        short: false,
    })
}

/// A tiny request to check a provider works ("Test" in Settings).
pub fn test_task() -> Task {
    Task {
        system: "Reply with exactly the word OK and nothing else.".into(),
        prompt: "Reply with OK.".into(),
        short: true,
    }
}

/// Model replies sometimes come fenced; a commit message is the text inside.
pub fn clean_message(text: &str) -> String {
    let t = text.trim();
    let t = t
        .strip_prefix("```")
        .and_then(|rest| rest.split_once('\n').map(|(_, body)| body))
        .and_then(|body| body.trim_end().strip_suffix("```"))
        .unwrap_or(t);
    t.trim().to_string()
}

// ─── Running ───

/// Requests in flight, by the id the webview gave, to cancel them.
static RUNNING: LazyLock<Mutex<HashMap<String, Arc<Notify>>>> = LazyLock::new(Default::default);

/// Stops that came before their request started (while its prompt was
/// still being built): the request ends as soon as it starts.
static CANCELLED_EARLY: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(Default::default);

pub fn cancel(id: &str) {
    let running = RUNNING.lock();
    if let Some(n) = running.get(id) {
        n.notify_one();
    } else {
        let mut early = CANCELLED_EARLY.lock();
        // Ids are never reused; a stop for one that never runs is dropped
        // with the rest once there are many.
        if early.len() > 256 {
            early.clear();
        }
        early.insert(id.to_string());
    }
}

#[derive(Serialize, Clone)]
struct Delta<'a> {
    id: &'a str,
    text: &'a str,
}

async fn dispatch(
    provider: &Provider,
    task: &Task,
    cancel: &Notify,
    on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    match provider {
        Provider::Anthropic { model } => {
            let key = KeySlot::anthropic().key().ok_or_else(|| {
                ai_err(
                    "ai-key-required",
                    "No Anthropic API key: add one in Settings → AI",
                )
            })?;
            let model = anthropic::pick_model(model.as_deref());
            anthropic::stream(&anthropic::api_base(), &key, &model, task, cancel, on_text).await
        }
        Provider::Cli { cli, model, path } => {
            cli::run(
                *cli,
                model.as_deref(),
                path.as_deref(),
                task,
                cancel,
                on_text,
            )
            .await
        }
        Provider::Openai {
            id,
            base_url,
            model,
        } => {
            let key = KeySlot::custom(id, base_url).stored();
            openai::stream(base_url, key.as_deref(), model, task, cancel, on_text).await
        }
    }
}

/// Run a task on a provider, streaming its text to the webview under `id`.
pub async fn run<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    provider: &Provider,
    task: Task,
) -> Result<String, AppError> {
    run_streaming(id, provider, &task, |t| {
        let _ = app.emit("ai-delta", Delta { id, text: t });
    })
    .await
}

/// Run a task under `id` (for `cancel`), handing each piece to `on_text`.
async fn run_streaming(
    id: &str,
    provider: &Provider,
    task: &Task,
    on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    let notify = Arc::new(Notify::new());
    {
        let mut running = RUNNING.lock();
        if CANCELLED_EARLY.lock().remove(id) {
            return Err(ai_err("cancelled", "Cancelled"));
        }
        running.insert(id.to_string(), notify.clone());
    }
    let result = dispatch(provider, task, &notify, on_text).await;
    RUNNING.lock().remove(id);
    result
}

/// Models an OpenAI-compatible provider offers.
pub async fn list_models(id: &str, base_url: &str) -> Result<Vec<String>, AppError> {
    let key = KeySlot::custom(id, base_url).stored();
    openai::list_models(base_url, key.as_deref()).await
}

#[cfg(test)]
pub(crate) mod test_server {
    //! A local HTTP server answering every request with one response.
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

    pub struct Server {
        pub url: String,
        seen: Seen,
        server: Arc<tiny_http::Server>,
    }

    impl Server {
        /// (path, headers, body) of each request.
        pub fn requests(&self) -> Vec<(String, String, String)> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.server.unblock();
        }
    }

    pub fn serve(status: u16, body: String) -> Server {
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let seen: Seen = Arc::default();
        let (srv, log) = (server.clone(), seen.clone());
        std::thread::spawn(move || {
            for mut req in srv.incoming_requests() {
                let mut b = String::new();
                let _ = req.as_reader().read_to_string(&mut b);
                let headers = req
                    .headers()
                    .iter()
                    .map(|h| format!("{}: {}", h.field, h.value))
                    .collect::<Vec<_>>()
                    .join("\n");
                log.lock()
                    .unwrap()
                    .push((req.url().to_string(), headers, b));
                let _ = req.respond(
                    tiny_http::Response::from_string(body.clone()).with_status_code(status),
                );
            }
        });
        Server { url, seen, server }
    }

    pub fn sse(events: &[serde_json::Value]) -> String {
        events
            .iter()
            .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn unfences_commit_messages() {
        assert_eq!(
            clean_message("```\nfix: a\n\nbody\n```\n"),
            "fix: a\n\nbody"
        );
        assert_eq!(clean_message("```text\nfix: a\n```"), "fix: a");
        assert_eq!(clean_message("  fix: a \n"), "fix: a");
    }

    #[test]
    fn builds_the_commit_prompt_from_staged_changes() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "one\n", "feat: first");
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        let err = commit_message_prompt(repo, None, &[], false).unwrap_err();
        assert!(err.to_string().starts_with("ai-nothing-staged"));

        git_run(repo, &["add", "a.txt"]);
        let p = commit_message_prompt(repo, Some("closes #4"), &[], false).unwrap();
        assert!(p.contains("feat: first"));
        assert!(p.contains("+two"));
        assert!(p.contains("<developer_note>closes #4</developer_note>"));
        let e = explain_prompt(repo, "HEAD", false).unwrap();
        assert!(e.contains("feat: first"));
        assert!(explain_prompt(repo, "--output=x", false).is_err());
    }

    #[test]
    fn describes_files_the_commit_will_stage_without_staging_them() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "one\n", "feat: first");
        commit_file(repo, "gone.txt", "bye\n", "feat: second");
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(repo.join("new file.txt"), "fresh\n").unwrap();
        std::fs::write(repo.join("staged.txt"), "kept\n").unwrap();
        std::fs::write(repo.join("other.txt"), "not picked\n").unwrap();
        std::fs::remove_file(repo.join("gone.txt")).unwrap();
        git_run(repo, &["add", "staged.txt"]);
        let before = git_ok(repo, &["status", "--porcelain"]).unwrap();

        let paths = ["a.txt", "new file.txt", "gone.txt"].map(String::from);
        let p = commit_message_prompt(repo, None, &paths, false).unwrap();
        assert!(p.contains("+two"));
        assert!(p.contains("+fresh"));
        assert!(p.contains("-bye"));
        // What is already staged goes too, as in the commit.
        assert!(p.contains("+kept"));
        assert!(!p.contains("not picked"));
        // The real index is untouched.
        assert_eq!(git_ok(repo, &["status", "--porcelain"]).unwrap(), before);

        // Works before the first commit too.
        let dir = new_repo();
        std::fs::write(dir.path().join("x.txt"), "x\n").unwrap();
        let p = commit_message_prompt(dir.path(), None, &["x.txt".into()], false).unwrap();
        assert!(p.contains("+x"));
    }

    #[test]
    fn refuses_diffs_too_large_instead_of_cutting_them() {
        let big = "x".repeat(MAX_INPUT_BYTES + 1);
        assert!(check_size(&big, true)
            .unwrap_err()
            .to_string()
            .starts_with("ai-diff-too-large"));
    }

    #[tokio::test]
    async fn a_stop_before_the_request_starts_still_stops_it() {
        let id = "early-stop-test";
        cancel(id);
        let provider = Provider::Cli {
            cli: cli::CliKind::Claude,
            model: None,
            path: Some("/nonexistent/claude".into()),
        };
        let err = run_streaming(id, &provider, &test_task(), |_| {})
            .await
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("cancelled"), "{err}");
        // Once used, the stop is gone: a new run with that id goes ahead.
        assert!(!CANCELLED_EARLY.lock().contains(id));
        assert!(!RUNNING.lock().contains_key(id));
    }

    #[test]
    fn asks_before_sending_a_large_diff() {
        let large = "x".repeat(WARN_INPUT_BYTES + 1);
        let err = check_size(&large, false).unwrap_err().to_string();
        assert_eq!(err, format!("ai-diff-large: {}", WARN_INPUT_BYTES + 1));
        assert!(check_size(&large, true).is_ok());
        assert!(check_size("small", false).is_ok());
    }

    #[test]
    fn writes_the_commit_message_in_the_chosen_language() {
        let auto = commit_system(None);
        assert!(auto.contains("language, capitalization"));
        let es = commit_system(Some("es"));
        assert!(es.contains("write the message in Spanish"));
        assert!(commit_system(Some("de-AT")).contains("in German"));
        // An unknown code falls back to following the history.
        assert_eq!(commit_system(Some("xx")), auto);
        assert_eq!(language_name("pt-BR"), Some("Portuguese"));
    }

    #[test]
    fn key_slots_only_reach_our_own_credentials() {
        let q = KeySlot::custom("abc", "http://localhost:11434/v1")
            .query()
            .unwrap();
        assert_eq!(
            q,
            "protocol=http\nhost=localhost:11434\nusername=gitferrum-ai-abc\n"
        );
        assert!(KeySlot::anthropic()
            .query()
            .unwrap()
            .contains("host=api.anthropic.com"));
        // Someone else's credentials for the same host are out of reach.
        let theirs = KeySlot {
            url: "https://github.com".into(),
            user: "octocat".into(),
        };
        assert!(theirs.query().is_err());
        let odd = KeySlot::custom("a\nhost=x", "https://x.io");
        assert!(odd.query().is_err());
        assert!(KeySlot::custom("a", "not a url").query().is_err());
    }

    #[test]
    fn reads_provider_settings() {
        let p: Provider = serde_json::from_value(serde_json::json!({
            "kind": "openai", "id": "x", "baseUrl": "http://h/v1", "model": "m"
        }))
        .unwrap();
        assert_eq!(
            p,
            Provider::Openai {
                id: "x".into(),
                base_url: "http://h/v1".into(),
                model: "m".into()
            }
        );
        let p: Provider = serde_json::from_value(serde_json::json!({
            "kind": "cli", "cli": "codex", "model": null, "path": ""
        }))
        .unwrap();
        assert!(matches!(
            p,
            Provider::Cli {
                cli: cli::CliKind::Codex,
                ..
            }
        ));
    }
}
