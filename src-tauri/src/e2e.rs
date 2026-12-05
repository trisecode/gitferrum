//! End-to-end test bridge: the app's real commands on Tauri's mock runtime,
//! served over HTTP so a browser running the frontend (driven by Playwright)
//! can call them. Only built with the `e2e` feature.
//!
//! - `POST /invoke` `{"cmd": "...", "args": {...}}` → `{"ok": value}` or `{"err": value}`
//! - `GET /events?after=N` → `{"next": M, "events": [...]}`: events numbered
//!   above N (kept for a while, so several readers never take each other's)
//! - `POST /reset` → close every open repository (between tests)

use crate::state::AppState;
use parking_lot::Mutex;
use std::sync::Arc;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindowBuilder};

const EVENTS: &[&str] = &[
    "repo-changed",
    "network-progress",
    "terminal-output",
    "terminal-exit",
    "ai-delta",
];

pub fn serve(addr: &str) {
    let app = mock_builder()
        .manage(AppState::new())
        .manage(crate::terminal::Terminals::default())
        .invoke_handler(crate::app_commands!())
        .build(mock_context(noop_assets()))
        .expect("build mock app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("build mock window");

    let queue: Arc<Mutex<EventLog>> = Arc::default();
    for name in EVENTS {
        let q = queue.clone();
        let name = name.to_string();
        app.listen_any(name.clone(), move |e| {
            let payload: serde_json::Value =
                serde_json::from_str(e.payload()).unwrap_or(serde_json::Value::Null);
            q.lock()
                .push(serde_json::json!({ "event": name, "payload": payload }));
        });
    }

    let server = tiny_http::Server::http(addr).expect("bind e2e bridge");
    println!("e2e bridge listening on http://{addr}");

    for mut req in server.incoming_requests() {
        let webview = webview.clone();
        let queue = queue.clone();
        let handle = app.handle().clone();
        // Commands may block (network, long git runs): one thread per request.
        std::thread::spawn(move || {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let reply = match (req.method().as_str(), req.url()) {
                ("POST", "/invoke") => invoke(&webview, &body),
                ("GET", url) if url.starts_with("/events") => {
                    let after = url
                        .split("after=")
                        .nth(1)
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0);
                    queue.lock().since(after)
                }
                ("POST", "/reset") => {
                    let state = handle.state::<AppState>();
                    for path in state.get_open_repos() {
                        state.remove_repo(&path);
                    }
                    queue.lock().clear();
                    serde_json::Value::Null
                }
                ("GET", "/health") => serde_json::json!("ok"),
                _ => {
                    let _ = req.respond(tiny_http::Response::empty(404));
                    return;
                }
            };
            let header = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
            let _ = req
                .respond(tiny_http::Response::from_string(reply.to_string()).with_header(header));
        });
    }
}

/// Emitted events, numbered; the oldest are dropped past `KEEP`.
#[derive(Default)]
struct EventLog {
    next: u64,
    events: std::collections::VecDeque<(u64, serde_json::Value)>,
}

impl EventLog {
    const KEEP: usize = 20_000;

    fn push(&mut self, event: serde_json::Value) {
        self.next += 1;
        self.events.push_back((self.next, event));
        if self.events.len() > Self::KEEP {
            self.events.pop_front();
        }
    }

    fn clear(&mut self) {
        self.events.clear();
    }

    fn since(&self, after: u64) -> serde_json::Value {
        let events: Vec<_> = self
            .events
            .iter()
            .filter(|(n, _)| *n > after)
            .map(|(_, e)| e.clone())
            .collect();
        serde_json::json!({ "next": self.next, "events": events })
    }
}

fn invoke(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    body: &str,
) -> serde_json::Value {
    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => return serde_json::json!({ "err": format!("bad request: {e}") }),
    };
    let cmd = parsed["cmd"].as_str().unwrap_or_default().to_string();
    let args = parsed
        .get("args")
        .cloned()
        .filter(|a| !a.is_null())
        .unwrap_or_else(|| serde_json::json!({}));
    let request = InvokeRequest {
        cmd,
        callback: CallbackFn(0),
        error: CallbackFn(1),
        url: "http://tauri.localhost".parse().unwrap(),
        body: InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_string(),
    };
    match get_ipc_response(webview, request) {
        Ok(b) => {
            serde_json::json!({ "ok": b.deserialize::<serde_json::Value>().unwrap_or_default() })
        }
        Err(e) => serde_json::json!({ "err": e }),
    }
}
