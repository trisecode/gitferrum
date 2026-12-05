//! Claude, through the Anthropic Messages API: a commit message for the
//! staged changes, and an explanation of a commit.
//!
//! Replies stream (server-sent events) to the webview as "ai-delta" events
//! `{id, text}` while the command waits for the whole text. The API key is
//! kept in the user's git credential store under https://api.anthropic.com
//! (the system keychain with the usual helpers), or read from
//! `ANTHROPIC_API_KEY`.

use crate::error::AppError;
use crate::git::forge::credential;
use crate::git::operation::git_ok;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::Notify;

/// Models offered in Settings; the first is the default.
pub const MODELS: &[&str] = &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];
const API_VERSION: &str = "2026-10-21";
const KEY_HOST: &str = "api.anthropic.com";
const KEY_USER: &str = "api-key";
/// Diffs above this are refused, not cut: a message written from part of
/// the change would be wrong without saying so.
const MAX_INPUT_BYTES: usize = 1_500_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AiStatus {
    pub configured: bool,
    /// "store" (credential store) or "env" (ANTHROPIC_API_KEY).
    pub source: Option<&'static str>,
}

fn ai_err(code: &'static str, detail: impl Into<String>) -> AppError {
    AppError::Network {
        code,
        detail: detail.into(),
    }
}

// ─── Key ───

fn key_query() -> String {
    format!("protocol=https\nhost={KEY_HOST}\nusername={KEY_USER}\n\n")
}

fn stored_key() -> Option<String> {
    #[cfg(feature = "e2e")]
    if let Ok(key) = std::env::var("GITFERRUM_AI_KEY") {
        return Some(key);
    }
    let out = credential("fill", &key_query())?;
    out.lines()
        .find_map(|l| l.strip_prefix("password="))
        .map(str::to_string)
        .filter(|k| !k.is_empty())
}

fn env_key() -> Option<String> {
    std::env::var("ANTHROPIC_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub fn status() -> AiStatus {
    if stored_key().is_some() {
        AiStatus {
            configured: true,
            source: Some("store"),
        }
    } else if env_key().is_some() {
        AiStatus {
            configured: true,
            source: Some("env"),
        }
    } else {
        AiStatus {
            configured: false,
            source: None,
        }
    }
}

fn api_key() -> Result<String, AppError> {
    stored_key().or_else(env_key).ok_or_else(|| {
        ai_err(
            "ai-key-required",
            "No Anthropic API key: add one in Settings → AI",
        )
    })
}

pub fn set_key(key: &str) -> Result<(), AppError> {
    let key = key.trim();
    if key.is_empty() || key.contains(['\n', '\r']) {
        return Err(AppError::Other("Invalid API key".into()));
    }
    let _ = credential("reject", &key_query());
    let input = format!("protocol=https\nhost={KEY_HOST}\nusername={KEY_USER}\npassword={key}\n\n");
    let _ = credential("approve", &input);
    // Without a credential helper git keeps nothing: say so.
    if stored_key().as_deref() != Some(key) {
        return Err(ai_err(
            "no-credential-helper",
            "git has no credential helper to keep the key (git config credential.helper)",
        ));
    }
    Ok(())
}

pub fn clear_key() {
    let _ = credential("reject", &key_query());
}

// ─── Prompts ───

const COMMIT_SYSTEM: &str = "You write git commit messages for changes a developer has staged. \
Reply with the commit message only: no preamble, no quotes, no code fences. \
The first line is a summary in the imperative mood of at most 72 characters. \
When the change needs explaining, add a blank line and a short body, wrapped at 72 columns, \
that says what changed and why; do not list every file. \
Follow the conventions the repository's recent commit messages show \
(prefixes such as Conventional Commits, language, capitalization).";

fn explain_system(language: &str) -> String {
    format!(
        "You explain a git commit to a developer reading a repository's history. \
Say what the commit changes and the likely reason, then point out what a reviewer should notice: \
behaviour changes, risky edits, missing tests. Be concise, in short Markdown paragraphs and lists, \
without restating the diff line by line. Write in {language}."
    )
}

fn language_name(locale: &str) -> &'static str {
    match locale.split(['-', '_']).next().unwrap_or("") {
        "es" => "Spanish",
        "pt" => "Portuguese",
        _ => "English",
    }
}

fn check_size(text: &str) -> Result<(), AppError> {
    if text.len() > MAX_INPUT_BYTES {
        return Err(ai_err(
            "ai-diff-too-large",
            format!("{} KB of changes", text.len() / 1024),
        ));
    }
    Ok(())
}

const DIFF_ARGS: &[&str] = &["--no-color", "--no-ext-diff", "--find-renames"];

/// The user message for a commit message: branch, recent subjects (for
/// the style) and the staged diff.
pub fn commit_message_prompt(repo: &Path, hint: Option<&str>) -> Result<String, AppError> {
    let mut args = vec!["diff", "--cached"];
    args.extend(DIFF_ARGS);
    let mut stat_args = args.clone();
    stat_args.push("--stat");
    let stat = git_ok(repo, &stat_args)?;
    if stat.trim().is_empty() {
        return Err(ai_err("ai-nothing-staged", "Nothing is staged"));
    }
    let diff = git_ok(repo, &args)?;
    check_size(&diff)?;
    let branch = git_ok(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    // An unborn branch has no log.
    let recent =
        git_ok(repo, &["log", "-n", "10", "--no-merges", "--format=%s"]).unwrap_or_default();

    let mut prompt = format!("<branch>{}</branch>\n", branch.trim());
    if !recent.trim().is_empty() {
        prompt += &format!(
            "<recent_commit_subjects>\n{}</recent_commit_subjects>\n",
            recent
        );
    }
    prompt +=
        &format!("<staged_files>\n{stat}</staged_files>\n<staged_diff>\n{diff}</staged_diff>\n");
    if let Some(h) = hint.map(str::trim).filter(|h| !h.is_empty()) {
        prompt += &format!("<developer_note>{h}</developer_note>\n");
    }
    prompt += "Write the commit message for these staged changes.";
    Ok(prompt)
}

pub fn explain_prompt(repo: &Path, oid: &str) -> Result<String, AppError> {
    if oid.starts_with('-') {
        return Err(AppError::Other("Invalid commit".into()));
    }
    let mut args = vec!["show", "--stat", "--patch", "--format=fuller"];
    args.extend(DIFF_ARGS);
    args.push(oid);
    args.push("--");
    let show = git_ok(repo, &args)?;
    check_size(&show)?;
    Ok(format!("<commit>\n{show}</commit>\nExplain this commit."))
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

// ─── Streaming ───

/// Splits a server-sent event stream into the JSON of its `data:` lines.
#[derive(Default)]
struct SseParser {
    buf: Vec<u8>,
}

impl SseParser {
    fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
        self.buf.extend(chunk.iter().filter(|b| **b != b'\r'));
        let mut out = Vec::new();
        while let Some(end) = self.buf.windows(2).position(|w| w == b"\n\n") {
            let event: Vec<u8> = self.buf.drain(..end + 2).collect();
            let text = String::from_utf8_lossy(&event);
            let data: String = text
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(str::trim_start)
                .collect::<Vec<_>>()
                .join("\n");
            if let Ok(v) = serde_json::from_str(&data) {
                out.push(v);
            }
        }
        out
    }
}

#[derive(Debug, PartialEq)]
enum Event {
    Text(String),
    Stop(String),
    Error(String),
}

fn interpret(v: &Value) -> Option<Event> {
    match v["type"].as_str()? {
        "content_block_delta" if v["delta"]["type"] == "text_delta" => {
            Some(Event::Text(v["delta"]["text"].as_str()?.to_string()))
        }
        "message_delta" => v["delta"]["stop_reason"]
            .as_str()
            .map(|s| Event::Stop(s.to_string())),
        "error" => Some(Event::Error(
            v["error"]["message"]
                .as_str()
                .unwrap_or("stream error")
                .to_string(),
        )),
        _ => None,
    }
}

pub struct Request {
    pub model: String,
    pub system: String,
    pub prompt: String,
    pub max_tokens: u32,
    /// low | medium | high
    pub effort: &'static str,
}

impl Request {
    fn body(&self) -> Value {
        let mut body = json!({
            "model": self.model,
            "max_tokens": self.max_tokens,
            "stream": true,
            "system": self.system,
            "messages": [{ "role": "user", "content": self.prompt }],
            "output_config": { "effort": self.effort },
        });
        if fallback_capable(&self.model) {
            // A declined request is re-run on a model the API picks.
            body["fallbacks"] = json!("default");
        }
        body
    }
}

fn fallback_capable(model: &str) -> bool {
    matches!(model, "claude-opus-5-5" | "claude-sonnet-5-5")
}

pub fn pick_model(model: Option<&str>) -> String {
    model
        .filter(|m| MODELS.contains(m))
        .unwrap_or(MODELS[0])
        .to_string()
}

fn api_base() -> String {
    #[cfg(feature = "e2e")]
    if let Ok(url) = std::env::var("GITFERRUM_AI_API") {
        return url;
    }
    "https://api.anthropic.com".into()
}

fn client() -> Result<reqwest::Client, AppError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent("GitFerrum")
        .connect_timeout(std::time::Duration::from_secs(15))
        // Between chunks: thinking can pause the stream for a while.
        .read_timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| AppError::Other(e.to_string()))
}

/// Requests in flight, by the id the webview gave, to cancel them.
static RUNNING: LazyLock<Mutex<HashMap<String, Arc<Notify>>>> = LazyLock::new(Default::default);

pub fn cancel(id: &str) {
    if let Some(n) = RUNNING.lock().get(id) {
        n.notify_one();
    }
}

/// Stream one reply; `on_text` gets each piece. Resolves to the whole text.
async fn stream(
    base: &str,
    key: &str,
    req: &Request,
    cancel: &Notify,
    mut on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    let mut http = client()?
        .post(format!("{base}/v1/messages"))
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .json(&req.body());
    if fallback_capable(&req.model) {
        http = http.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    let mut resp = tokio::select! {
        r = http.send() => r.map_err(|e| ai_err("offline", e.to_string()))?,
        _ = cancel.notified() => return Err(ai_err("cancelled", "Cancelled")),
    };
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let msg = v["error"]["message"]
            .as_str()
            .unwrap_or("request failed")
            .to_string();
        return Err(match status.as_u16() {
            401 | 403 => ai_err("ai-auth", msg),
            code => ai_err("ai-error", format!("{msg} [{code}]")),
        });
    }

    let mut parser = SseParser::default();
    let mut text = String::new();
    let mut stop = None;
    loop {
        let chunk = tokio::select! {
            c = resp.chunk() => c.map_err(|e| ai_err("offline", e.to_string()))?,
            _ = cancel.notified() => return Err(ai_err("cancelled", "Cancelled")),
        };
        let Some(chunk) = chunk else { break };
        for v in parser.push(&chunk) {
            match interpret(&v) {
                Some(Event::Text(t)) => {
                    on_text(&t);
                    text += &t;
                }
                Some(Event::Stop(s)) => stop = Some(s),
                Some(Event::Error(e)) => return Err(ai_err("ai-error", e)),
                None => {}
            }
        }
    }
    match stop.as_deref() {
        Some("refusal") => Err(ai_err("ai-refused", "Claude declined this request")),
        Some("max_tokens") => Err(ai_err("ai-error", "The reply was cut off (max_tokens)")),
        _ if text.trim().is_empty() => Err(ai_err("ai-error", "Empty reply")),
        _ => Ok(text),
    }
}

#[derive(Serialize, Clone)]
struct Delta<'a> {
    id: &'a str,
    text: &'a str,
}

/// Run a request, streaming its text to the webview under `id`.
pub async fn run<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    req: Request,
) -> Result<String, AppError> {
    let key = api_key()?;
    let notify = Arc::new(Notify::new());
    RUNNING.lock().insert(id.to_string(), notify.clone());
    let result = stream(&api_base(), &key, &req, &notify, |t| {
        let _ = app.emit("ai-delta", Delta { id, text: t });
    })
    .await;
    RUNNING.lock().remove(id);
    result
}

pub fn commit_request(
    repo: &Path,
    model: Option<&str>,
    hint: Option<&str>,
) -> Result<Request, AppError> {
    Ok(Request {
        model: pick_model(model),
        system: COMMIT_SYSTEM.into(),
        prompt: commit_message_prompt(repo, hint)?,
        max_tokens: 16_000,
        effort: "low",
    })
}

pub fn explain_request(
    repo: &Path,
    oid: &str,
    model: Option<&str>,
    locale: Option<&str>,
) -> Result<Request, AppError> {
    Ok(Request {
        model: pick_model(model),
        system: explain_system(language_name(locale.unwrap_or("en"))),
        prompt: explain_prompt(repo, oid)?,
        max_tokens: 32_000,
        effort: "medium",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::operation::tests::{commit_file, new_repo, run as git_run};

    #[test]
    fn parses_server_sent_events_across_chunks() {
        let mut p = SseParser::default();
        let a = b"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel";
        let b = b"lo\"}}\r\n\r\nevent: ping\ndata: {\"type\":\"ping\"}\n\n";
        assert!(p.push(a).is_empty());
        let events = p.push(b);
        assert_eq!(events.len(), 2);
        assert_eq!(interpret(&events[0]), Some(Event::Text("Hello".into())));
        assert_eq!(interpret(&events[1]), None);
    }

    #[test]
    fn reads_stop_reasons_and_errors() {
        let stop = json!({"type":"message_delta","delta":{"stop_reason":"refusal"}});
        assert_eq!(interpret(&stop), Some(Event::Stop("refusal".into())));
        let err =
            json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}});
        assert_eq!(interpret(&err), Some(Event::Error("Overloaded".into())));
        // Thinking is not shown.
        let thinking =
            json!({"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"x"}});
        assert_eq!(interpret(&thinking), None);
    }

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
    fn picks_known_models_only() {
        assert_eq!(pick_model(None), "claude-opus-5-5");
        assert_eq!(pick_model(Some("claude-haiku-5-5")), "claude-haiku-5-5");
        assert_eq!(pick_model(Some("gpt-4")), "claude-opus-5-5");
        let r = Request {
            model: "claude-haiku-5-5".into(),
            system: String::new(),
            prompt: String::new(),
            max_tokens: 1,
            effort: "low",
        };
        assert!(r.body().get("fallbacks").is_none());
        assert!(r.body().get("temperature").is_none());
    }

    #[test]
    fn builds_the_commit_prompt_from_staged_changes() {
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "one\n", "feat: first");
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        let err = commit_message_prompt(repo, None).unwrap_err();
        assert!(err.to_string().starts_with("ai-nothing-staged"));

        git_run(repo, &["add", "a.txt"]);
        let p = commit_message_prompt(repo, Some("closes #4")).unwrap();
        assert!(p.contains("feat: first"));
        assert!(p.contains("+two"));
        assert!(p.contains("<developer_note>closes #4</developer_note>"));
        let e = explain_prompt(repo, "HEAD").unwrap();
        assert!(e.contains("feat: first"));
        assert!(explain_prompt(repo, "--output=x").is_err());
    }

    #[test]
    fn refuses_diffs_too_large_instead_of_cutting_them() {
        let big = "x".repeat(MAX_INPUT_BYTES + 1);
        assert!(check_size(&big)
            .unwrap_err()
            .to_string()
            .starts_with("ai-diff-too-large"));
    }

    fn sse(events: &[Value]) -> String {
        events
            .iter()
            .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
            .collect()
    }

    type Seen = Arc<std::sync::Mutex<Vec<(String, String)>>>;

    fn serve(status: u16, body: String) -> (String, Seen, Arc<tiny_http::Server>) {
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let url = format!("http://{}", server.server_addr().to_ip().unwrap());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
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
                log.lock().unwrap().push((headers, b));
                let _ = req.respond(
                    tiny_http::Response::from_string(body.clone()).with_status_code(status),
                );
            }
        });
        (url, seen, server)
    }

    fn request(model: &str) -> Request {
        Request {
            model: model.into(),
            system: "sys".into(),
            prompt: "hi".into(),
            max_tokens: 100,
            effort: "low",
        }
    }

    #[tokio::test]
    async fn streams_a_reply() {
        let body = sse(&[
            json!({"type":"message_start","message":{}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"fix: "}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"typo"}}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
            json!({"type":"message_stop"}),
        ]);
        let (url, seen, server) = serve(200, body);
        let mut pieces = Vec::new();
        let text = stream(
            &url,
            "k",
            &request("claude-opus-5-5"),
            &Notify::new(),
            |t| pieces.push(t.to_string()),
        )
        .await
        .unwrap();
        server.unblock();
        assert_eq!(text, "fix: typo");
        assert_eq!(pieces, ["fix: ", "typo"]);
        let (headers, body) = seen.lock().unwrap()[0].clone();
        assert!(headers.contains("x-api-key: k"));
        assert!(headers.contains("anthropic-version: 2026-10-21"));
        assert!(headers.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["stream"], true);
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["output_config"]["effort"], "low");
    }

    #[tokio::test]
    async fn reports_refusals_and_api_errors() {
        let body = sse(&[json!({"type":"message_delta","delta":{"stop_reason":"refusal"}})]);
        let (url, _, server) = serve(200, body);
        let err = stream(
            &url,
            "k",
            &request("claude-haiku-5-5"),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        server.unblock();
        assert!(err.to_string().starts_with("ai-refused"));

        let (url, _, server) = serve(401, json!({"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}).to_string());
        let err = stream(
            &url,
            "bad",
            &request("claude-haiku-5-5"),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        server.unblock();
        assert_eq!(err.to_string(), "ai-auth: invalid x-api-key");
    }
}
