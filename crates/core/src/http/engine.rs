use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_channel::oneshot;
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use thiserror::Error;
use tokio::runtime::Runtime;
use tokio::task::AbortHandle;
use url::Url;

use crate::format::{apply_query_params, decode_response_body, normalize_url};
use crate::model::{HttpRequestSpec, HttpResponseData, RequestBody};

/// Structured HTTP execution errors with clear diagnostics for the UI.
#[derive(Debug, Error, Clone, serde::Serialize, serde::Deserialize)]
pub enum HttpError {
    #[error("Empty URL — enter a request URL before sending.")]
    EmptyUrl,
    #[error("Invalid URL '{url}': {reason}")]
    InvalidUrl { url: String, reason: String },
    #[error("Invalid header '{name}': {reason}")]
    InvalidHeader { name: String, reason: String },
    #[error("Request timed out after {timeout_ms} ms.")]
    Timeout { timeout_ms: u64 },
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Request cancelled.")]
    Cancelled,
    #[error("HTTP request failed: {0}")]
    RequestFailed(String),
}

/// Handle to an in-flight HTTP request that can be cancelled from the UI thread.
#[derive(Debug, Clone)]
pub struct RunningRequest {
    abort_handle: AbortHandle,
}

impl RunningRequest {
    /// Immediately cancel the in-flight request.
    pub fn cancel(&self) {
        self.abort_handle.abort();
    }
}

/// Shared asynchronous HTTP execution engine bridging GPUI with a Tokio runtime.
#[derive(Clone)]
pub struct HttpEngine {
    runtime: Arc<Runtime>,
    client: reqwest::Client,
}

impl HttpEngine {
    /// Create a new HTTP engine backed by a multi-threaded Tokio runtime.
    pub fn new() -> Result<Self, HttpError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("pulse-http")
            .enable_all()
            .build()
            .map_err(|err| {
                HttpError::RequestFailed(format!("Failed to initialize runtime: {err}"))
            })?;

        let client = reqwest::Client::builder()
            .cookie_store(true)
            .user_agent(concat!("Pulse/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|err| {
                HttpError::RequestFailed(format!("Failed to build HTTP client: {err}"))
            })?;

        Ok(Self {
            runtime: Arc::new(runtime),
            client,
        })
    }

    /// Spawn an HTTP request on the Tokio runtime and return a cancellation handle
    /// plus a GPUI-compatible `oneshot::Receiver` for the result.
    pub fn execute(
        &self,
        spec: HttpRequestSpec,
    ) -> (
        RunningRequest,
        oneshot::Receiver<Result<HttpResponseData, HttpError>>,
    ) {
        let (tx, rx) = oneshot::channel();
        let client = self.client.clone();

        let join_handle = self.runtime.spawn(async move {
            let outcome = execute_once(&client, spec).await;
            let _ = tx.send(outcome);
        });

        (
            RunningRequest {
                abort_handle: join_handle.abort_handle(),
            },
            rx,
        )
    }

    /// Access the underlying Tokio runtime handle (useful in tests and Phase 3 OAuth loopback).
    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }
}

async fn execute_once(
    client: &reqwest::Client,
    spec: HttpRequestSpec,
) -> Result<HttpResponseData, HttpError> {
    let raw_url = spec.url.trim();
    if raw_url.is_empty() {
        return Err(HttpError::EmptyUrl);
    }

    let url_with_params = if spec.params.is_empty() {
        raw_url.to_string()
    } else {
        apply_query_params(raw_url, &spec.params)
    };
    let normalized = normalize_url(&url_with_params);
    let parsed_url = Url::parse(&normalized).map_err(|err| HttpError::InvalidUrl {
        url: normalized.clone(),
        reason: err.to_string(),
    })?;

    let mut headers = HeaderMap::new();
    let mut has_explicit_content_type = false;
    for row in &spec.headers {
        if !row.enabled || row.key.trim().is_empty() {
            continue;
        }
        let name = HeaderName::from_bytes(row.key.trim().as_bytes()).map_err(|err| {
            HttpError::InvalidHeader {
                name: row.key.clone(),
                reason: err.to_string(),
            }
        })?;
        if name == CONTENT_TYPE {
            has_explicit_content_type = true;
        }
        let value =
            HeaderValue::from_str(row.value.trim()).map_err(|err| HttpError::InvalidHeader {
                name: row.key.clone(),
                reason: err.to_string(),
            })?;
        headers.append(name, value);
    }

    if !has_explicit_content_type
        && let Some(default_ct) = spec.body.default_content_type()
        && !spec.body.is_empty()
    {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(default_ct));
    }

    let mut request = client
        .request(spec.method.to_reqwest(), parsed_url)
        .headers(headers);

    if let Some(timeout_ms) = spec.timeout_ms.filter(|&ms| ms > 0) {
        request = request.timeout(Duration::from_millis(timeout_ms));
    }

    match &spec.body {
        RequestBody::None => {}
        RequestBody::Raw { content, .. } => {
            if !content.is_empty() {
                request = request.body(content.clone());
            }
        }
        RequestBody::FormUrlEncoded { fields } => {
            let pairs: Vec<(&str, &str)> = fields
                .iter()
                .filter(|r| r.enabled && !r.key.trim().is_empty())
                .map(|r| (r.key.as_str(), r.value.as_str()))
                .collect();
            request = request.form(&pairs);
        }
    }

    let started = Instant::now();
    let response = request
        .send()
        .await
        .map_err(|err| map_reqwest_error(err, spec.timeout_ms))?;

    let status_code = response.status();
    let status = status_code.as_u16();
    let status_text = status_code.canonical_reason().unwrap_or("").to_string();
    let version = format!("{:?}", response.version());
    let final_url = response.url().to_string();

    let response_headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().map(str::to_owned).unwrap_or_else(|_| {
                    let hex = v
                        .as_bytes()
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("[hex] {hex}")
                }),
            )
        })
        .collect();
    let raw_headers = response
        .headers()
        .iter()
        .map(|(key, value)| (key.as_str().to_owned(), value.as_bytes().to_vec()))
        .collect();

    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned);

    let bytes = response
        .bytes()
        .await
        .map_err(|err| map_reqwest_error(err, spec.timeout_ms))?;
    let elapsed_ms = started.elapsed().as_millis();
    let size_bytes = bytes.len();
    let body = decode_response_body(&bytes, content_type.as_deref());

    Ok(HttpResponseData {
        status,
        status_text,
        version,
        final_url,
        headers: response_headers,
        raw_headers,
        body,
        size_bytes,
        elapsed_ms,
    })
}

fn map_reqwest_error(err: reqwest::Error, timeout_ms: Option<u64>) -> HttpError {
    if err.is_timeout() {
        return HttpError::Timeout {
            timeout_ms: timeout_ms.unwrap_or(30_000),
        };
    }
    if err.is_connect() {
        return HttpError::ConnectionFailed(err.to_string());
    }
    HttpError::RequestFailed(err.to_string())
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::model::{HttpMethod, KeyValueRow, RawBodyKind};

    async fn spawn_mock_server(
        response_raw: &'static str,
        delay: Option<Duration>,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            if let Some(d) = delay {
                tokio::time::sleep(d).await;
            }
            let _ = socket.write_all(response_raw.as_bytes()).await;
            let _ = socket.shutdown().await;
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn test_execute_get_json_response() {
        let engine = HttpEngine::new().unwrap();
        let rt = engine.runtime_handle();

        let (base_url, server_task) = rt.block_on(spawn_mock_server(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Test: pulse\r\nContent-Length: 19\r\n\r\n{\"message\":\"hello\"}",
            None,
        ));

        let mut spec = HttpRequestSpec::new("Test GET");
        spec.url = format!("{base_url}/items");
        spec.params = vec![KeyValueRow::new("limit", "10")];
        spec.headers.push(KeyValueRow::new("X-Custom", "abc"));

        let (_running, rx) = engine.execute(spec);
        let resp = rt.block_on(rx).unwrap().unwrap();
        let captured = rt.block_on(server_task).unwrap();

        assert!(captured.starts_with("GET /items?limit=10 HTTP/1.1"));
        assert!(captured.to_ascii_lowercase().contains("x-custom: abc"));
        assert_eq!(resp.status, 200);
        assert_eq!(resp.status_text, "OK");
        assert_eq!(resp.header_value("x-test"), Some("pulse"));
        assert_eq!(resp.body.language(), "json");
        assert!(resp.body.as_text(true).contains("\"message\": \"hello\""));
    }

    #[test]
    fn test_execute_post_json_body() {
        let engine = HttpEngine::new().unwrap();
        let rt = engine.runtime_handle();

        let (base_url, server_task) = rt.block_on(spawn_mock_server(
            "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"id\": 123}",
            None,
        ));

        let mut spec = HttpRequestSpec::new("Create");
        spec.method = HttpMethod::Post;
        spec.url = format!("{base_url}/users");
        spec.body = RequestBody::Raw {
            kind: RawBodyKind::Json,
            content: r#"{"name":"Ada"}"#.to_string(),
        };

        let (_running, rx) = engine.execute(spec);
        let resp = rt.block_on(rx).unwrap().unwrap();
        let captured = rt.block_on(server_task).unwrap();

        assert!(captured.starts_with("POST /users HTTP/1.1"));
        assert!(
            captured
                .to_ascii_lowercase()
                .contains("content-type: application/json")
        );
        assert!(captured.ends_with(r#"{"name":"Ada"}"#));
        assert_eq!(resp.status, 201);
    }

    #[test]
    fn test_cancel_in_flight_request() {
        let engine = HttpEngine::new().unwrap();
        let rt = engine.runtime_handle();

        let (base_url, _server_task) = rt.block_on(spawn_mock_server(
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
            Some(Duration::from_secs(5)),
        ));

        let mut spec = HttpRequestSpec::new("Slow");
        spec.url = base_url;

        let (running, rx) = engine.execute(spec);
        running.cancel();

        // When aborted, the oneshot sender is dropped and rx resolves to Err(Canceled).
        let recv_result = rt.block_on(rx);
        assert!(recv_result.is_err());
    }

    #[test]
    fn test_empty_url_returns_error() {
        let engine = HttpEngine::new().unwrap();
        let rt = engine.runtime_handle();
        let spec = HttpRequestSpec::new("Empty");
        let (_running, rx) = engine.execute(spec);
        let err = rt.block_on(rx).unwrap().unwrap_err();
        assert!(matches!(err, HttpError::EmptyUrl));
    }
}
