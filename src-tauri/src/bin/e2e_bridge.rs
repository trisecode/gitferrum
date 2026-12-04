//! Serves the app's commands over HTTP for the Playwright end-to-end tests.
//! `cargo run --features e2e --bin e2e_bridge -- 127.0.0.1:1431`

fn main() {
    let addr = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:1431".into());
    gitferrum_app_lib::e2e::serve(&addr);
}
