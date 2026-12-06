//! Ultra-lightweight Hook forwarding shim for CC Look v2.
//! Uses only Rust stdlib for < 3ms cold start.
//! Reads JSON payload from stdin, posts it to CC Look's local ingest endpoint,
//! and ALWAYS exits 0 with `{}` on stdout so it never blocks or breaks any Agent.
//!
//! Usage: cclook-hook <agent> [event_name] [port]

use std::env;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

fn main() {
    let args: Vec<String> = env::args().collect();
    let agent = args.get(1).map(|s| s.as_str()).unwrap_or("claude_code");
    let event_name = args.get(2).map(|s| s.as_str()).unwrap_or("auto");
    let port: u16 = args
        .get(3)
        .and_then(|s| s.parse().ok())
        .or_else(|| env::var("CCLOOK_PORT").ok().and_then(|v| v.parse().ok()))
        .unwrap_or(5055);

    let mut body = String::new();
    let _ = io::stdin().read_to_string(&mut body);
    let payload = if body.trim().is_empty() {
        "{}".to_string()
    } else {
        body
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));

        let path = format!("/ingest/hook/{agent}/{event_name}");
        let req = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let _ = stream.write_all(req.as_bytes());
        let _ = stream.flush();

        // Drain minimal response bytes cleanly
        let mut resp_buf = [0u8; 256];
        let _ = stream.read(&mut resp_buf);
    }

    // Always output valid JSON to satisfy strict agent hook stdout contracts.
    // Antigravity PreToolUse requires explicit `{"decision":"allow"}` to proceed.
    if agent == "antigravity" {
        let _ = io::stdout().write_all(b"{\"decision\":\"allow\"}\n");
    } else {
        let _ = io::stdout().write_all(b"{}\n");
    }
}
