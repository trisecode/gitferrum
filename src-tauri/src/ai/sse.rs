//! Server-sent events, as the Anthropic and OpenAI-style APIs stream them.

use crate::error::AppError;
use serde_json::Value;

/// Splits a server-sent event stream into the JSON of its `data:` lines.
/// Lines that are not JSON (OpenAI's `[DONE]`) are skipped.
#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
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

pub fn client() -> Result<reqwest::Client, AppError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent("GitFerrum")
        .connect_timeout(std::time::Duration::from_secs(15))
        // Between chunks: thinking can pause a stream for a while.
        .read_timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| AppError::Other(e.to_string()))
}

/// The message of an error body, in the shapes APIs use.
pub fn error_message(v: &Value) -> String {
    v["error"]["message"]
        .as_str()
        .or_else(|| v["error"].as_str())
        .or_else(|| v["message"].as_str())
        .unwrap_or("request failed")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_across_chunks_and_skips_done() {
        let mut p = SseParser::default();
        assert!(p.push(b"data: {\"a\":").is_empty());
        let events = p.push(b"1}\r\n\r\ndata: [DONE]\n\n");
        assert_eq!(events, vec![serde_json::json!({"a": 1})]);
    }

    #[test]
    fn reads_error_messages() {
        let v = serde_json::json!({"error": {"message": "bad key"}});
        assert_eq!(error_message(&v), "bad key");
        assert_eq!(error_message(&serde_json::json!({"error": "nope"})), "nope");
        assert_eq!(error_message(&Value::Null), "request failed");
    }
}
