//! Minimal Connect-RPC client (connect+json) hand-rolled over `reqwest`.
//!
//! Antigravity's `language_server` exposes a Connect protocol server on loopback.
//! Two encodings coexist on the same paths:
//!
//! * **server-streaming RPCs** (`StreamAgentStateUpdates`, `ProjectUpdatesStream`, …)
//!   speak `application/connect+json`, with every request/response message wrapped in
//!   a 5-byte envelope (1 flag byte + 4 byte big-endian length + payload);
//! * **REST-style RPCs** (`SearchConversations`, `GetConversationMetadata`, …) speak
//!   plain `application/json` and answer an envelope with `HTTP 415`.
//!
//! Keeping both variants here avoids pulling in `tonic`/`prost` plus Antigravity's
//! (unpublished) proto descriptor set — the wire payloads are JSON either way.

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use reqwest::Client;
use serde_json::Value;

/// gRPC service exposed by the Antigravity language server.
pub const SERVICE: &str = "exa.language_server_pb.LanguageServerService";

/// CSRF header expected by the language server's `CsrfInterceptor`.
pub const CSRF_HEADER: &str = "x-antigravity-csrf-token";

#[derive(Debug)]
pub enum ConnectError {
    /// Transport / HTTP layer failure (connect refused, timeout, …).
    Http(String),
    /// Non-2xx response without a decodable Connect error body.
    Status { code: u16, body: String },
    /// A well-formed Connect error envelope (`{"error":{"code","message"}}`).
    Rpc { code: String, message: String },
    /// Body was not valid JSON.
    Decode(String),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::Http(msg) => write!(f, "http: {msg}"),
            ConnectError::Status { code, body } => {
                let trimmed: String = body.chars().take(200).collect();
                write!(f, "http {code}: {trimmed}")
            }
            ConnectError::Rpc { code, message } => write!(f, "rpc {code}: {message}"),
            ConnectError::Decode(msg) => write!(f, "decode: {msg}"),
        }
    }
}

impl std::error::Error for ConnectError {}

impl ConnectError {
    /// True when retrying the very same request is likely to succeed
    /// (everything except an explicit auth / not-found rejection).
    pub fn is_retryable(&self) -> bool {
        !matches!(
            self,
            ConnectError::Rpc {
                code,
                ..
            } if code == "unauthenticated" || code == "permission_denied" || code == "unimplemented"
        )
    }
}

/// Wrap a JSON payload in a Connect length-prefixed envelope (flag byte `0`).
pub fn envelope(payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(payload.len() + 5);
    buf.push(0u8);
    buf.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    buf.extend_from_slice(payload);
    buf
}

fn rpc_error(value: &Value) -> Option<ConnectError> {
    let err = value.get("error")?;
    Some(ConnectError::Rpc {
        code: err
            .get("code")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        message: err
            .get("message")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| value.to_string()),
    })
}

/// Incremental decoder for Connect's length-prefixed message frames.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed raw bytes and drain every now-complete frame.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Result<Value, ConnectError>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            if self.buf.len() < 5 {
                break;
            }
            let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]) as usize;
            if self.buf.len() < 5 + len {
                break;
            }
            let payload: Vec<u8> = self.buf[5..5 + len].to_vec();
            self.buf.drain(..5 + len);
            out.push(match serde_json::from_slice::<Value>(&payload) {
                Ok(value) => match rpc_error(&value) {
                    Some(err) => Err(err),
                    None => Ok(value),
                },
                Err(e) => Err(ConnectError::Decode(e.to_string())),
            });
        }
        out
    }
}

/// A loopback Connect-RPC client bound to one language-server instance.
pub struct ConnectClient {
    client: Client,
    base: String,
    token: String,
}

impl ConnectClient {
    pub fn new(base: impl Into<String>, token: impl Into<String>) -> Self {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_default();
        Self {
            client,
            base: base.into().trim_end_matches('/').to_string(),
            token: token.into(),
        }
    }

    /// Swap the CSRF token in place (the token rotates whenever the language
    /// server restarts, while the port usually stays put).
    pub fn set_token(&mut self, token: impl Into<String>) {
        self.token = token.into();
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, method: &str) -> String {
        format!("{}/{SERVICE}/{method}", self.base)
    }

    /// Unary call using the plain-JSON encoding accepted by the REST-style methods.
    pub async fn unary(&self, method: &str, body: &Value) -> Result<Value, ConnectError> {
        let payload = serde_json::to_string(body).map_err(|e| ConnectError::Decode(e.to_string()))?;
        let resp = self
            .client
            .post(self.url(method))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(CSRF_HEADER, &self.token)
            .body(payload)
            .send()
            .await
            .map_err(|e| ConnectError::Http(e.to_string()))?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| ConnectError::Http(e.to_string()))?;

        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(err) = rpc_error(&value) {
                return Err(err);
            }
            if status.is_success() {
                return Ok(value);
            }
        }
        if status.is_success() {
            return Ok(Value::Null);
        }
        Err(ConnectError::Status {
            code: status.as_u16(),
            body: text,
        })
    }

    /// Server-streaming call using the enveloped `connect+json` encoding.
    pub async fn stream(&self, method: &str, body: &Value) -> Result<ConnectStream, ConnectError> {
        let payload = serde_json::to_vec(body).map_err(|e| ConnectError::Decode(e.to_string()))?;
        let resp = self
            .client
            .post(self.url(method))
            .header(reqwest::header::CONTENT_TYPE, "application/connect+json")
            .header(reqwest::header::ACCEPT, "application/connect+json")
            .header(CSRF_HEADER, &self.token)
            .body(envelope(&payload))
            .send()
            .await
            .map_err(|e| ConnectError::Http(e.to_string()))?;

        if !resp.status().is_success() {
            let code = resp.status().as_u16();
            let text = resp
                .text()
                .await
                .unwrap_or_else(|_| String::from(""));
            return Err(ConnectError::Status { code, body: text });
        }

        let bytes = resp
            .bytes_stream()
            .map(|r| r.map_err(|e| ConnectError::Http(e.to_string())));

        let inner = futures_util::stream::unfold(
            (bytes, FrameDecoder::new(), VecDeque::new()),
            |(mut source, mut decoder, mut queue)| async move {
                loop {
                    if let Some(item) = queue.pop_front() {
                        return Some((item, (source, decoder, queue)));
                    }
                    match source.next().await {
                        Some(Ok(chunk)) => queue.extend(decoder.push(&chunk)),
                        Some(Err(err)) => queue.push_back(Err(err)),
                        None => return None,
                    }
                }
            },
        );

        Ok(ConnectStream {
            inner: Box::pin(inner),
        })
    }
}

/// Decoded stream of Connect messages.
pub struct ConnectStream {
    inner: std::pin::Pin<Box<dyn Stream<Item = Result<Value, ConnectError>> + Send>>,
}

impl Stream for ConnectStream {
    type Item = Result<Value, ConnectError>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}