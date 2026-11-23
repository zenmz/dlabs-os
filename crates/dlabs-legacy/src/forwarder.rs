//! Streaming reverse proxy forwarder to the legacy backend.

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{self, HeaderMap, HeaderName, HeaderValue};
use axum::http::{StatusCode, Uri};
use axum::response::Response;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use std::collections::HashSet;
use std::net::IpAddr;

const HOP_BY_HOP_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailers",
    "transfer-encoding",
    "upgrade",
];

/// Reverse proxy forwarder targeting the legacy PHP/Octane backend.
#[derive(Clone, Debug)]
pub struct LegacyForwarder {
    legacy_port: u16,
    client: Client<HttpConnector, Body>,
}

impl LegacyForwarder {
    /// Creates a new forwarder with connection pooling targeting 127.0.0.1:{legacy_port}.
    pub fn new(legacy_port: u16) -> Self {
        let mut connector = HttpConnector::new();
        connector.enforce_http(true);
        connector.set_keepalive(Some(std::time::Duration::from_secs(60)));
        connector.set_nodelay(true);

        let client = Client::builder(TokioExecutor::new())
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .build(connector);

        Self {
            legacy_port,
            client,
        }
    }

    /// Target legacy port this forwarder routes to.
    pub fn legacy_port(&self) -> u16 {
        self.legacy_port
    }

    /// Forwards an HTTP request to the legacy backend with full request and response streaming.
    pub async fn forward(&self, req: Request, client_ip: Option<IpAddr>) -> Response {
        // 1. Check for WebSocket upgrade - Reverb listens on its own port.
        if Self::is_websocket_upgrade(req.headers()) {
            return Self::websocket_not_proxied_response();
        }

        // 2. Build upstream target URI.
        let path_and_query = req
            .uri()
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/");

        let target_uri_str = format!("http://127.0.0.1:{}{}", self.legacy_port, path_and_query);
        let target_uri = match target_uri_str.parse::<Uri>() {
            Ok(uri) => uri,
            Err(e) => {
                tracing::error!("Failed to parse upstream target URI '{target_uri_str}': {e}");
                return Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Invalid upstream target URI",
                    "core.invalid_upstream_uri",
                );
            }
        };

        // 3. Prepare headers: strip hop-by-hop headers, preserve Host/Origin, add X-Forwarded-*.
        let (parts, body) = req.into_parts();
        let stripped_headers = Self::collect_hop_by_hop(&parts.headers);

        let mut upstream_req = match axum::http::Request::builder()
            .method(parts.method)
            .uri(target_uri)
            .version(parts.version)
            .body(body)
        {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("Failed to build upstream request: {e}");
                return Self::error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to build proxy request",
                    "core.proxy_request_error",
                );
            }
        };

        let req_headers = upstream_req.headers_mut();
        for (name, value) in &parts.headers {
            if !stripped_headers.contains(name.as_str()) {
                req_headers.insert(name.clone(), value.clone());
            }
        }

        Self::inject_forwarded_headers(req_headers, &parts.headers, client_ip, self.legacy_port);

        // 4. Send request through hyper connection pool.
        match self.client.request(upstream_req).await {
            Ok(upstream_resp) => {
                let (resp_parts, resp_body) = upstream_resp.into_parts();
                let resp_stripped = Self::collect_hop_by_hop(&resp_parts.headers);

                let mut client_resp = Response::builder().status(resp_parts.status);
                if let Some(headers_mut) = client_resp.headers_mut() {
                    for (name, value) in &resp_parts.headers {
                        if !resp_stripped.contains(name.as_str()) {
                            headers_mut.insert(name.clone(), value.clone());
                        }
                    }
                }

                client_resp
                    .body(Body::new(resp_body))
                    .unwrap_or_else(|_| Response::new(Body::empty()))
            }
            Err(err) => {
                tracing::warn!(
                    "Legacy backend at 127.0.0.1:{} unavailable: {err}",
                    self.legacy_port
                );
                Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Legacy backend unavailable",
                    "core.legacy_unavailable",
                )
            }
        }
    }

    fn is_websocket_upgrade(headers: &HeaderMap) -> bool {
        let upgrade_header = headers
            .get(header::UPGRADE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.eq_ignore_ascii_case("websocket"))
            .unwrap_or(false);

        let connection_header = headers
            .get(header::CONNECTION)
            .and_then(|v| v.to_str().ok())
            .map(|s| {
                s.split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
            })
            .unwrap_or(false);

        upgrade_header || connection_header
    }

    fn websocket_not_proxied_response() -> Response {
        Self::error_response(
            StatusCode::BAD_REQUEST,
            "WebSocket upgrades are not proxied. Reverb listens on its own port.",
            "core.websocket_not_proxied",
        )
    }

    fn error_response(status: StatusCode, message: &str, key: &str) -> Response {
        let payload = serde_json::json!({
            "message": message,
            "key": key,
            "params": {}
        });

        let body_bytes = serde_json::to_vec(&payload).unwrap_or_default();
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body_bytes))
            .unwrap_or_else(|_| Response::new(Body::empty()))
    }

    fn collect_hop_by_hop(headers: &HeaderMap) -> HashSet<String> {
        let mut stripped = HashSet::new();
        for &h in HOP_BY_HOP_HEADERS {
            stripped.insert(h.to_string());
        }

        if let Some(conn_header) = headers.get(header::CONNECTION)
            && let Ok(conn_val) = conn_header.to_str()
        {
            for token in conn_val.split(',') {
                let clean = token.trim().to_ascii_lowercase();
                if !clean.is_empty() {
                    stripped.insert(clean);
                }
            }
        }

        stripped
    }

    fn inject_forwarded_headers(
        target_headers: &mut HeaderMap,
        original_headers: &HeaderMap,
        client_ip: Option<IpAddr>,
        legacy_port: u16,
    ) {
        // X-Forwarded-For
        let ip_str = client_ip
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let xff = match original_headers.get("x-forwarded-for") {
            Some(existing) => {
                if let Ok(s) = existing.to_str() {
                    format!("{s}, {ip_str}")
                } else {
                    ip_str
                }
            }
            None => ip_str,
        };

        if let Ok(val) = HeaderValue::from_str(&xff) {
            target_headers.insert(HeaderName::from_static("x-forwarded-for"), val);
        }

        // X-Forwarded-Proto
        if !target_headers.contains_key("x-forwarded-proto") {
            target_headers.insert(
                HeaderName::from_static("x-forwarded-proto"),
                HeaderValue::from_static("http"),
            );
        }

        // X-Forwarded-Host
        if !target_headers.contains_key("x-forwarded-host") {
            let host_val = original_headers
                .get(header::HOST)
                .cloned()
                .unwrap_or_else(|| {
                    HeaderValue::from_str(&format!("127.0.0.1:{legacy_port}"))
                        .unwrap_or_else(|_| HeaderValue::from_static("127.0.0.1"))
                });
            target_headers.insert(HeaderName::from_static("x-forwarded-host"), host_val);
        }
    }
}
