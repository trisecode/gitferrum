//! End-to-end test bridge: the app's real commands on Tauri's mock runtime,
//! served over HTTP so a browser running the frontend (driven by Playwright)
//! can call them. Only built with the `e2e` feature.
//!
//! - `POST /invoke` `{"cmd": "...", "args": {...}}` → `{"ok": value}` or `{"err": value}`
//! - `GET /events` → events the backend emitted since the last call
//! - `POST /reset` → close every open repository (between tests)

use crate::state::AppState;
use parking_lot::Mutex;
use std::sync::Arc;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindowBuilder};

const EVENTS: &[&str] = &["repo-changed", "network-progress"];

pub fn serve(addr: &str) {
    let app = mock_builder()
        .manage(AppState::new())
        .invoke_handler(crate::app_commands!())
        .build(mock_context(noop_assets()))
        .expect("build mock app");
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("build mock window");

    let queue: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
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
                ("GET", "/events") => serde_json::Value::Array(std::mem::take(&mut *queue.lock())),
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
