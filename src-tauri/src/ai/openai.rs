//! Any OpenAI-compatible Chat Completions API: OpenAI itself, OpenRouter,
//! Groq, DeepSeek, Mistral, or a local Ollama / LM Studio server.

use super::anthropic::finish;
use super::sse::{client, error_message, SseParser};
use super::{ai_err, Task};
use crate::error::AppError;
use serde_json::{json, Value};
use tokio::sync::Notify;

fn endpoint(base: &str, path: &str) -> String {
    format!("{}/{path}", base.trim().trim_end_matches('/'))
}

fn check_status(status: reqwest::StatusCode, text: &str) -> Result<(), AppError> {
    if status.is_success() {
        return Ok(());
    }
    let msg = error_message(&serde_json::from_str(text).unwrap_or(Value::Null));
    Err(match status.as_u16() {
        401 | 403 => ai_err("ai-auth", msg),
        code => ai_err("ai-error", format!("{msg} [{code}]")),
    })
}

fn send_error(e: reqwest::Error) -> AppError {
    ai_err("offline", e.to_string())
}

pub(super) async fn stream(
    base: &str,
    key: Option<&str>,
    model: &str,
    task: &Task,
    cancel: &Notify,
    mut on_text: impl FnMut(&str),
) -> Result<String, AppError> {
    if model.trim().is_empty() {
        return Err(ai_err("ai-error", "No model chosen for this provider"));
    }
    let mut http = client()?
        .post(endpoint(base, "chat/completions"))
        .json(&json!({
            "model": model.trim(),
            "stream": true,
            "messages": [
                { "role": "system", "content": task.system },
                { "role": "user", "content": task.prompt },
            ],
        }));
    if let Some(k) = key {
        http = http.bearer_auth(k);
    }
    let mut resp = tokio::select! {
        r = http.send() => r.map_err(send_error)?,
        _ = cancel.notified() => return Err(ai_err("cancelled", "Cancelled")),
    };
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        check_status(status, &text)?;
        return Err(ai_err("ai-error", format!("[{status}]")));
    }

    let mut parser = SseParser::default();
    let mut text = String::new();
    let mut stop: Option<String> = None;
    loop {
        let chunk = tokio::select! {
            c = resp.chunk() => c.map_err(send_error)?,
            _ = cancel.notified() => return Err(ai_err("cancelled", "Cancelled")),
        };
        let Some(chunk) = chunk else { break };
        for v in parser.push(&chunk) {
            if v.get("error").is_some() {
                return Err(ai_err("ai-error", error_message(&v)));
            }
            let choice = &v["choices"][0];
            if let Some(t) = choice["delta"]["content"].as_str() {
                on_text(t);
                text += t;
            }
            if let Some(r) = choice["finish_reason"].as_str() {
                stop = Some(r.to_string());
            }
        }
    }
    finish(stop.as_deref(), text)
}

/// Model ids the server offers (GET /models), sorted.
pub async fn list_models(base: &str, key: Option<&str>) -> Result<Vec<String>, AppError> {
    let mut http = client()?.get(endpoint(base, "models"));
    if let Some(k) = key {
        http = http.bearer_auth(k);
    }
    let resp = http.send().await.map_err(send_error)?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    check_status(status, &text)?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let mut ids: Vec<String> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str().map(str::to_string))
        .collect();
    ids.sort();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::super::test_server::serve;
    use super::*;

    fn task() -> Task {
        Task {
            system: "sys".into(),
            prompt: "hi".into(),
            short: true,
        }
    }

    fn chunk(content: &str, finish: Option<&str>) -> String {
        let v = json!({"choices":[{"index":0,"delta":{"content":content},"finish_reason":finish}]});
        format!("data: {v}\n\n")
    }

    #[tokio::test]
    async fn streams_chat_completions() {
        let body = chunk("fix: ", None) + &chunk("typo", Some("stop")) + "data: [DONE]\n\n";
        let srv = serve(200, body);
        let mut pieces = Vec::new();
        let text = stream(
            &format!("{}/v1/", srv.url),
            Some("sk"),
            "gpt-x",
            &task(),
            &Notify::new(),
            |t| pieces.push(t.to_string()),
        )
        .await
        .unwrap();
        assert_eq!(text, "fix: typo");
        assert_eq!(pieces.len(), 2);
        let (path, headers, body) = srv.requests()[0].clone();
        assert_eq!(path, "/v1/chat/completions");
        assert!(
            headers.contains("authorization: Bearer sk")
                || headers.contains("Authorization: Bearer sk")
        );
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["model"], "gpt-x");
        assert_eq!(body["messages"][0]["role"], "system");
    }

    #[tokio::test]
    async fn sends_no_key_to_local_servers_and_reports_errors() {
        let srv = serve(
            404,
            json!({"error":{"message":"model not found"}}).to_string(),
        );
        let err = stream(&srv.url, None, "llama", &task(), &Notify::new(), |_| {})
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "ai-error: model not found [404]");
        let (_, headers, _) = srv.requests()[0].clone();
        assert!(!headers.to_lowercase().contains("authorization"));

        let srv = serve(200, chunk("partial", Some("length")));
        let err = stream(&srv.url, None, "llama", &task(), &Notify::new(), |_| {})
            .await
            .unwrap_err();
        assert!(err.to_string().contains("cut off"));
    }

    #[tokio::test]
    async fn lists_models() {
        let srv = serve(200, json!({"data":[{"id":"b"},{"id":"a"}]}).to_string());
        assert_eq!(list_models(&srv.url, None).await.unwrap(), ["a", "b"]);
    }
}
