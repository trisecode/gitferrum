//! A tiny HTTP server standing in for a service's API in tests.

use super::{Api, ForgeKind, ForgeRepo};
use crate::git::network::Credentials;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub url: String,
    pub auth: String,
    pub body: serde_json::Value,
}

pub struct Mock {
    pub url: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    server: Arc<tiny_http::Server>,
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.server.unblock();
    }
}

/// Routes: (method, path, status, body). A path without "?" matches any
/// query string. Unknown routes answer 404.
pub fn serve(routes: Vec<(&str, &str, u16, serde_json::Value)>) -> Mock {
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let routes: Vec<(String, String, u16, String)> = routes
        .into_iter()
        .map(|(m, p, s, b)| (m.to_string(), p.to_string(), s, b.to_string()))
        .collect();
    let (srv, log) = (server.clone(), seen.clone());
    std::thread::spawn(move || {
        for mut req in srv.incoming_requests() {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let method = req.method().to_string();
            let full = req.url().to_string();
            let auth = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Authorization"))
                .map(|h| h.value.to_string())
                .unwrap_or_default();
            log.lock().unwrap().push(Seen {
                method: method.clone(),
                url: full.clone(),
                auth,
                body: serde_json::from_str(&body).unwrap_or(serde_json::Value::Null),
            });
            let path = full.split('?').next().unwrap_or("");
            let hit = routes.iter().find(|(m, p, _, _)| {
                *m == method
                    && (if p.contains('?') {
                        *p == full
                    } else {
                        p == path
                    })
            });
            let (status, text) = hit
                .map(|(_, _, s, b)| (*s, b.clone()))
                .unwrap_or((404, r#"{"message":"Not Found"}"#.into()));
            let header = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
            let _ = req.respond(
                tiny_http::Response::from_string(text)
                    .with_status_code(status)
                    .with_header(header),
            );
        }
    });
    Mock { url, seen, server }
}

impl Mock {
    pub fn api(&self, kind: ForgeKind, owner: &str, name: &str) -> Api {
        self.api_with(kind, owner, name, "", "tok")
    }

    pub fn api_with(
        &self,
        kind: ForgeKind,
        owner: &str,
        name: &str,
        user: &str,
        token: &str,
    ) -> Api {
        let repo = ForgeRepo {
            kind,
            host: "example.test".into(),
            owner: owner.into(),
            name: name.into(),
            remote: "origin".into(),
            web_url: format!("https://example.test/{owner}/{name}"),
            api: self.url.clone(),
        };
        Api::new(
            repo,
            Some(Credentials {
                username: user.into(),
                password: token.into(),
                remember: false,
            }),
        )
        .unwrap()
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}
