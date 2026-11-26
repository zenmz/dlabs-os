use reqwest::header::{HeaderName, HeaderValue};
use std::time::Duration;
use url::Url;

use crate::capabilities::bindings::dlabsos::plugin::http_client::HttpResponse;

/// Dispatches an outbound HTTP request using reqwest.
pub async fn http_send(
    _client: &reqwest::Client,
    method: &str,
    url_str: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<HttpResponse, String> {
    let method = reqwest::Method::from_bytes(method.as_bytes())
        .map_err(|e| format!("Invalid HTTP method '{method}': {e}"))?;

    let url = Url::parse(url_str).map_err(|e| format!("Invalid URL '{url_str}': {e}"))?;

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;
    let mut req = client.request(method, url).timeout(timeout);

    for (k, v) in headers {
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_bytes(v.as_bytes()),
        ) {
            req = req.header(hn, hv);
        }
    }

    if let Some(b) = body {
        req = req.body(b.to_vec());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    let status = resp.status().as_u16();

    let mut resp_headers = Vec::new();
    for (k, v) in resp.headers() {
        if let Ok(v_str) = v.to_str() {
            resp_headers.push((k.as_str().to_string(), v_str.to_string()));
        }
    }

    let body_bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read response body: {e}"))?;

    Ok(HttpResponse {
        status,
        headers: resp_headers,
        body: body_bytes.to_vec(),
    })
}
