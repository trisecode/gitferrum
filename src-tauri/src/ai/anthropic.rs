//! The Anthropic Messages API (an API key, billed per token).

use super::sse::{client, error_message, SseParser};
use super::{ai_err, Task};
use crate::error::AppError;
use serde_json::{json, Value};
use tokio::sync::Notify;

/// Models offered in Settings; the first is the default.
pub const MODELS: &[&str] = &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];
const API_VERSION: &str = "2026-10-21";

#[derive(Debug, PartialEq)]
pub(super) enum Event {
    Text(String),
    Stop(String),
    Error(String),
}

/// One Messages API stream event (the Claude Code CLI forwards the same).
pub(super) fn interpret(v: &Value) -> Option<Event> {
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

pub fn pick_model(model: Option<&str>) -> String {
    model
        .filter(|m| MODELS.contains(m))
        .unwrap_or(MODELS[0])
        .to_string()
}

fn fallback_capable(model: &str) -> bool {
    matches!(model, "claude-opus-5-5" | "claude-sonnet-5-5")
}

pub(super) fn body(model: &str, task: &Task) -> Value {
    let (max_tokens, effort) = if task.short {
        (16_000, "low")
    } else {
        (32_000, "medium")
    };
    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "system": task.system,
        "messages": [{ "role": "user", "content": task.prompt }],
        "output_config": { "effort": effort },
    });
    if fallback_capable(model) {
        // A declined request is re-run on a model the API picks.
        body["fallbacks"] = json!("default");
    }
    body
}

pub fn api_base() -> String {
    #[cfg(feature = "e2e")]
    if let Ok(url) = std::env::var("GITFERRUM_AI_API") {
        return url;
    }
    "https://api.anthropic.com".into()
}

/// Stream one reply; `on_text` gets each piece. Resolves to the whole text.
pub(super) async fn stream(
    base: &str,
    key: &str,
    model: &str,
    task: &Task,
    cancel: &Notify,
    mut on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    let mut http = client()?
        .post(format!("{base}/v1/messages"))
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .json(&body(model, task));
    if fallback_capable(model) {
        http = http.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    let mut resp = tokio::select! {
        r = http.send() => r.map_err(|e| ai_err("offline", e.to_string()))?,
        _ = cancel.notified() => return Err(ai_err("cancelled", "Cancelled")),
    };
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        let msg = error_message(&serde_json::from_str(&text).unwrap_or(Value::Null));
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
    finish(stop.as_deref(), text)
}

pub(super) fn finish(stop: Option<&str>, text: String) -> Result<String, AppError> {
    match stop {
        Some("refusal") => Err(ai_err("ai-refused", "The model declined this request")),
        Some("max_tokens") | Some("length") => {
            Err(ai_err("ai-error", "The reply was cut off (max tokens)"))
        }
        _ if text.trim().is_empty() => Err(ai_err("ai-error", "Empty reply")),
        _ => Ok(text),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_server::{serve, sse};
    use super::*;

    fn task() -> Task {
        Task {
            system: "sys".into(),
            prompt: "hi".into(),
            short: true,
        }
    }

    #[test]
    fn reads_stop_reasons_and_errors() {
        let stop = json!({"type":"message_delta","delta":{"stop_reason":"refusal"}});
        assert_eq!(interpret(&stop), Some(Event::Stop("refusal".into())));
        let err = json!({"type":"error","error":{"message":"Overloaded"}});
        assert_eq!(interpret(&err), Some(Event::Error("Overloaded".into())));
        let thinking =
            json!({"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"x"}});
        assert_eq!(interpret(&thinking), None);
    }

    #[test]
    fn picks_known_models_only() {
        assert_eq!(pick_model(None), "claude-opus-5-5");
        assert_eq!(pick_model(Some("claude-haiku-5-5")), "claude-haiku-5-5");
        assert_eq!(pick_model(Some("gpt-4")), "claude-opus-5-5");
        let b = body("claude-haiku-5-5", &task());
        assert!(b.get("fallbacks").is_none());
        assert!(b.get("temperature").is_none());
    }

    #[tokio::test]
    async fn streams_a_reply() {
        let body = sse(&[
            json!({"type":"message_start","message":{}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"fix: "}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"typo"}}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
        ]);
        let srv = serve(200, body);
        let mut pieces = Vec::new();
        let text = stream(
            &srv.url,
            "k",
            "claude-opus-5-5",
            &task(),
            &Notify::new(),
            |t| pieces.push(t.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(text, "fix: typo");
        assert_eq!(pieces, ["fix: ", "typo"]);
        let (path, headers, body) = srv.requests()[0].clone();
        assert_eq!(path, "/v1/messages");
        assert!(headers.contains("x-api-key: k"));
        assert!(headers.contains("anthropic-version: 2026-10-21"));
        assert!(headers.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["output_config"]["effort"], "low");
    }

    #[tokio::test]
    async fn reports_refusals_and_api_errors() {
        let srv = serve(
            200,
            sse(&[json!({"type":"message_delta","delta":{"stop_reason":"refusal"}})]),
        );
        let err = stream(
            &srv.url,
            "k",
            "claude-haiku-5-5",
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(err.to_string().starts_with("ai-refused"));

        let srv = serve(
            401,
            json!({"type":"error","error":{"message":"invalid x-api-key"}}).to_string(),
        );
        let err = stream(
            &srv.url,
            "bad",
            "claude-haiku-5-5",
            &task(),
            &Notify::new(),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(err.to_string(), "ai-auth: invalid x-api-key");
    }
}
