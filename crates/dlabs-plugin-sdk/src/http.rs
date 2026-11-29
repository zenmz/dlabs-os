use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::api_error::ApiError;
use crate::package::Package;

/// HTTP request method.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
    Patch,
    Head,
    Options,
    Custom(String),
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Method::Get => write!(f, "GET"),
            Method::Post => write!(f, "POST"),
            Method::Put => write!(f, "PUT"),
            Method::Delete => write!(f, "DELETE"),
            Method::Patch => write!(f, "PATCH"),
            Method::Head => write!(f, "HEAD"),
            Method::Options => write!(f, "OPTIONS"),
            Method::Custom(s) => write!(f, "{s}"),
        }
    }
}

impl Method {
    pub fn from_str_loose(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "GET" => Method::Get,
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "DELETE" => Method::Delete,
            "PATCH" => Method::Patch,
            "HEAD" => Method::Head,
            "OPTIONS" => Method::Options,
            other => Method::Custom(other.to_string()),
        }
    }
}

/// HTTP headers collection with case-insensitive lookup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    inner: HashMap<String, Vec<String>>,
}

impl Headers {
    pub fn new() -> Self {
        Self {
            inner: HashMap::new(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let key = name.to_ascii_lowercase();
        self.inner
            .get(&key)
            .and_then(|v| v.first().map(|s| s.as_str()))
    }

    pub fn get_all(&self, name: &str) -> &[String] {
        let key = name.to_ascii_lowercase();
        self.inner.get(&key).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let name_str = name.into();
        let key = name_str.to_ascii_lowercase();
        self.inner.insert(key, vec![value.into()]);
    }

    pub fn append(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let name_str = name.into();
        let key = name_str.to_ascii_lowercase();
        self.inner.entry(key).or_default().push(value.into());
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Vec<String>)> {
        self.inner.iter()
    }
}

impl<'a> IntoIterator for &'a Headers {
    type Item = (&'a String, &'a Vec<String>);
    type IntoIter = std::collections::hash_map::Iter<'a, String, Vec<String>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

/// Incoming HTTP request for plugin handlers.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub path: String,
    pub query_string: String,
    pub headers: Headers,
    pub body: Vec<u8>,
    pub path_params: HashMap<String, String>,
}

impl Request {
    pub fn new(method: Method, path: impl Into<String>) -> Self {
        let path_str = path.into();
        let (p, q) = match path_str.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (path_str, String::new()),
        };
        Self {
            method,
            path: p,
            query_string: q,
            headers: Headers::new(),
            body: Vec::new(),
            path_params: HashMap::new(),
        }
    }

    pub fn get(path: impl Into<String>) -> Self {
        Self::new(Method::Get, path)
    }

    pub fn post(path: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        let mut req = Self::new(Method::Post, path);
        req.body = body.into();
        req
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.path_params.get(name).map(|s| s.as_str())
    }

    pub fn text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.body)
    }

    #[allow(clippy::result_large_err)]
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, ApiError> {
        serde_json::from_slice(&self.body)
            .map_err(|e| ApiError::bad_request("http.invalid_json", format!("Invalid JSON: {e}")))
    }

    /// Query parameters decoded as `application/x-www-form-urlencoded` (like PHP `$_GET`).
    pub fn query_params(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for pair in self.query_string.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            map.insert(form_decode(k), form_decode(v));
        }
        map
    }

    pub fn locale(&self) -> &str {
        if let Some(loc) = self.headers.get("x-dlabsos-locale") {
            return loc;
        }
        if let Some(loc) = self.headers.get("accept-language") {
            let primary = loc.split(',').next().unwrap_or(loc).trim();
            let lang = primary.split(';').next().unwrap_or(primary).trim();
            if !lang.is_empty() {
                return lang;
            }
        }
        "en"
    }
}

fn form_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex_pair = bytes.get(i + 1..i + 3).and_then(|pair| {
            let hi = (pair[0] as char).to_digit(16)?;
            let lo = (pair[1] as char).to_digit(16)?;
            Some((hi * 16 + lo) as u8)
        });
        match (bytes[i], hex_pair) {
            (b'+', _) => out.push(b' '),
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 2;
            }
            (other, _) => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Outgoing HTTP response from a plugin handler.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Headers,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: u16) -> Self {
        Self {
            status,
            headers: Headers::new(),
            body: Vec::new(),
        }
    }

    pub fn ok() -> Self {
        Self::new(200)
    }

    pub fn empty(status: u16) -> Self {
        Self::new(status)
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.set(name, value);
        self
    }

    pub fn text(s: impl Into<String>) -> Self {
        let text = s.into();
        let mut resp = Self::new(200);
        resp.headers
            .set("content-type", "text/plain; charset=utf-8");
        resp.body = text.into_bytes();
        resp
    }

    pub fn html(s: impl Into<String>) -> Self {
        let html = s.into();
        let mut resp = Self::new(200);
        resp.headers.set("content-type", "text/html; charset=utf-8");
        resp.body = html.into_bytes();
        resp
    }

    pub fn json<T: Serialize>(val: &T) -> Self {
        Self::status_json(200, val)
    }

    pub fn status_json<T: Serialize>(status: u16, val: &T) -> Self {
        let mut resp = Self::new(status);
        resp.headers.set("content-type", "application/json");
        resp.body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
        resp
    }
}

/// One uploaded part of a `multipart/form-data` request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub name: String,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl Request {
    /// The parts of a `multipart/form-data` body; an empty list when the request is not multipart.
    pub fn multipart(&self) -> Result<Vec<Upload>, String> {
        let content_type = self.headers.get("content-type").unwrap_or_default();
        if !content_type.to_ascii_lowercase().starts_with("multipart/form-data") {
            return Ok(Vec::new());
        }
        let boundary = content_type
            .split(';')
            .find_map(|part| part.trim().strip_prefix("boundary="))
            .map(|value| value.trim_matches('"').to_string())
            .ok_or_else(|| "multipart body has no boundary".to_string())?;
        Ok(parse_multipart(&self.body, &boundary))
    }
}

fn parse_multipart(body: &[u8], boundary: &str) -> Vec<Upload> {
    let marker = format!("--{boundary}").into_bytes();
    let mut parts = Vec::new();
    let mut position = 0usize;
    while let Some(start) = find_bytes(&body[position..], &marker) {
        let after = position + start + marker.len();
        if body[after..].starts_with(b"--") {
            break;
        }
        // Skip the CRLF that follows the boundary.
        let mut cursor = after;
        if body[cursor..].starts_with(b"\r\n") {
            cursor += 2;
        }
        let Some(header_end) = find_bytes(&body[cursor..], b"\r\n\r\n") else {
            break;
        };
        let headers = String::from_utf8_lossy(&body[cursor..cursor + header_end]).to_string();
        let content_start = cursor + header_end + 4;
        let next = find_bytes(&body[content_start..], &marker).map_or(body.len(), |offset| content_start + offset);
        let mut content_end = next;
        if content_end >= 2 && &body[content_end - 2..content_end] == b"\r\n" {
            content_end -= 2;
        }
        let mut upload = Upload { name: String::new(), filename: None, content_type: None, bytes: body[content_start..content_end].to_vec() };
        for line in headers.split("\r\n") {
            let Some((name, value)) = line.split_once(':') else { continue };
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-type" => upload.content_type = Some(value.to_string()),
                "content-disposition" => {
                    for piece in value.split(';') {
                        let piece = piece.trim();
                        if let Some(field) = piece.strip_prefix("name=") {
                            upload.name = field.trim_matches('"').to_string();
                        } else if let Some(file) = piece.strip_prefix("filename=") {
                            upload.filename = Some(file.trim_matches('"').to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        parts.push(upload);
        position = next;
        if position >= body.len() {
            break;
        }
    }
    parts
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// Conversion into an HTTP Response.
pub trait IntoResponse {
    fn into_response(self) -> Response;
}

impl IntoResponse for Response {
    fn into_response(self) -> Response {
        self
    }
}

impl IntoResponse for () {
    fn into_response(self) -> Response {
        Response::ok()
    }
}

impl IntoResponse for String {
    fn into_response(self) -> Response {
        Response::text(self)
    }
}

impl IntoResponse for &'static str {
    fn into_response(self) -> Response {
        Response::text(self)
    }
}

impl IntoResponse for Value {
    fn into_response(self) -> Response {
        Response::json(&self)
    }
}

impl<T: IntoResponse, E: IntoResponse> IntoResponse for Result<T, E> {
    fn into_response(self) -> Response {
        match self {
            Ok(v) => v.into_response(),
            Err(e) => e.into_response(),
        }
    }
}

/// Request extractor trait.
#[allow(clippy::result_large_err)]
pub trait FromRequest: Sized {
    fn from_request(req: &Request) -> Result<Self, ApiError>;
}

impl FromRequest for Request {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        Ok(req.clone())
    }
}

/// JSON body extractor.
#[derive(Debug, Clone, Copy, Default)]
pub struct Json<T>(pub T);

impl<T: DeserializeOwned> FromRequest for Json<T> {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        let val = req.json::<T>()?;
        Ok(Json(val))
    }
}

/// Query string extractor.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<T>(pub T);

impl<T: DeserializeOwned> FromRequest for Query<T> {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        let map = req.query_params();
        let val_map: HashMap<String, Value> = map
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        let json_val = Value::Object(val_map.into_iter().collect());
        let parsed = serde_json::from_value::<T>(json_val).map_err(|e| {
            ApiError::bad_request(
                "http.invalid_query",
                format!("Invalid query parameters: {e}"),
            )
        })?;
        Ok(Query(parsed))
    }
}

/// Path parameter extractor.
#[derive(Debug, Clone, Copy, Default)]
pub struct Path<T>(pub T);

impl<T: FromStr> FromRequest for Path<T> {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        if let Some((_, first_val)) = req.path_params.iter().next() {
            let parsed = first_val.parse::<T>().map_err(|_| {
                ApiError::bad_request("http.invalid_param", "Invalid path parameter format")
            })?;
            Ok(Path(parsed))
        } else {
            Err(ApiError::bad_request(
                "http.missing_param",
                "Missing path parameter",
            ))
        }
    }
}

/// Request locale extractor.
#[derive(Debug, Clone, Default)]
pub struct Locale(pub String);

impl FromRequest for Locale {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        Ok(Locale(req.locale().to_string()))
    }
}

/// Raw body extractor.
#[derive(Debug, Clone, Default)]
pub struct RawBody(pub Vec<u8>);

impl FromRequest for RawBody {
    fn from_request(req: &Request) -> Result<Self, ApiError> {
        Ok(RawBody(req.body.clone()))
    }
}

/// Route handler trait parameterized by argument extractor types.
pub trait Handler<T>: Send + Sync + 'static {
    fn call(&self, req: Request) -> Response;
}

// 0 arguments: fn() -> R
impl<F, R> Handler<()> for F
where
    F: Fn() -> R + Send + Sync + 'static,
    R: IntoResponse,
{
    fn call(&self, _req: Request) -> Response {
        (self)().into_response()
    }
}

// 1 extractor argument: fn(A) -> R
impl<F, A, R> Handler<(A,)> for F
where
    F: Fn(A) -> R + Send + Sync + 'static,
    A: FromRequest,
    R: IntoResponse,
{
    fn call(&self, req: Request) -> Response {
        match A::from_request(&req) {
            Ok(a) => (self)(a).into_response(),
            Err(err) => err.into_response(),
        }
    }
}

// 2 extractor arguments: fn(A, B) -> R
impl<F, A, B, R> Handler<(A, B)> for F
where
    F: Fn(A, B) -> R + Send + Sync + 'static,
    A: FromRequest,
    B: FromRequest,
    R: IntoResponse,
{
    fn call(&self, req: Request) -> Response {
        match (A::from_request(&req), B::from_request(&req)) {
            (Ok(a), Ok(b)) => (self)(a, b).into_response(),
            (Err(e), _) | (_, Err(e)) => e.into_response(),
        }
    }
}

// 3 extractor arguments: fn(A, B, C) -> R
impl<F, A, B, C, R> Handler<(A, B, C)> for F
where
    F: Fn(A, B, C) -> R + Send + Sync + 'static,
    A: FromRequest,
    B: FromRequest,
    C: FromRequest,
    R: IntoResponse,
{
    fn call(&self, req: Request) -> Response {
        match (
            A::from_request(&req),
            B::from_request(&req),
            C::from_request(&req),
        ) {
            (Ok(a), Ok(b), Ok(c)) => (self)(a, b, c).into_response(),
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => e.into_response(),
        }
    }
}

/// Type-erased handler stored in Route.
pub trait ErasedHandler: Send + Sync + 'static {
    fn call(&self, req: Request) -> Response;
}

struct HandlerWrapper<H, T>(H, std::marker::PhantomData<fn() -> T>);

impl<H, T> ErasedHandler for HandlerWrapper<H, T>
where
    H: Handler<T>,
    T: 'static,
{
    fn call(&self, req: Request) -> Response {
        self.0.call(req)
    }
}

struct Route {
    method: Method,
    #[allow(dead_code)]
    pattern: String,
    segments: Vec<RouteSegment>,
    handler: Arc<dyn ErasedHandler>,
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Route")
            .field("method", &self.method)
            .field("pattern", &self.pattern)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
enum RouteSegment {
    Exact(String),
    Param(String),
    Wildcard(String),
}

/// Plugin HTTP Router with pattern matching and parameter extraction.
#[derive(Default, Clone)]
pub struct Router {
    routes: Vec<Arc<Route>>,
}

impl fmt::Debug for Router {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Router")
            .field("routes_count", &self.routes.len())
            .finish()
    }
}

impl Router {
    pub fn new() -> Self {
        Self { routes: Vec::new() }
    }

    pub fn get<H, T>(&mut self, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        self.route(Method::Get, path, handler)
    }

    pub fn post<H, T>(&mut self, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        self.route(Method::Post, path, handler)
    }

    pub fn put<H, T>(&mut self, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        self.route(Method::Put, path, handler)
    }

    pub fn delete<H, T>(&mut self, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        self.route(Method::Delete, path, handler)
    }

    pub fn patch<H, T>(&mut self, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        self.route(Method::Patch, path, handler)
    }

    pub fn route<H, T>(&mut self, method: Method, path: &str, handler: H) -> &mut Self
    where
        H: Handler<T>,
        T: 'static,
    {
        let segments = parse_pattern(path);
        self.routes.push(Arc::new(Route {
            method,
            pattern: path.to_string(),
            segments,
            handler: Arc::new(HandlerWrapper(handler, std::marker::PhantomData)),
        }));
        self
    }

    /// Dispatch an incoming request through registered routes.
    pub fn dispatch(&self, mut req: Request) -> Response {
        let req_segments = split_path(&req.path);
        let mut matched_path_but_wrong_method = false;

        for route in &self.routes {
            if let Some(params) = match_route(&route.segments, &req_segments) {
                if route.method == req.method {
                    req.path_params = params;
                    return route.handler.call(req);
                } else {
                    matched_path_but_wrong_method = true;
                }
            }
        }

        // Try stripping /api/plugins/{slug}/... prefix if not matched directly
        if req_segments.len() >= 3 && req_segments[0] == "api" && req_segments[1] == "plugins" {
            let stripped_segments = req_segments[3..].to_vec();
            for route in &self.routes {
                if let Some(params) = match_route(&route.segments, &stripped_segments) {
                    if route.method == req.method {
                        req.path_params = params;
                        return route.handler.call(req);
                    } else {
                        matched_path_but_wrong_method = true;
                    }
                }
            }
        } else if req_segments.len() >= 2 {
            let stripped_segments = req_segments[1..].to_vec();
            for route in &self.routes {
                if let Some(params) = match_route(&route.segments, &stripped_segments) {
                    if route.method == req.method {
                        req.path_params = params;
                        return route.handler.call(req);
                    } else {
                        matched_path_but_wrong_method = true;
                    }
                }
            }
        }

        if matched_path_but_wrong_method {
            ApiError::new(405, "http.method_not_allowed", "Method not allowed").into_response()
        } else {
            ApiError::not_found(
                "http.route_not_found",
                format!("Route not found: {} {}", req.method, req.path),
            )
            .into_response()
        }
    }
}

fn split_path(path: &str) -> Vec<&str> {
    path.trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_pattern(pattern: &str) -> Vec<RouteSegment> {
    split_path(pattern)
        .into_iter()
        .map(|seg| {
            if let Some(name) = seg.strip_prefix(':') {
                RouteSegment::Param(name.to_string())
            } else if let Some(name) = seg.strip_prefix('*') {
                RouteSegment::Wildcard(name.to_string())
            } else {
                RouteSegment::Exact(seg.to_string())
            }
        })
        .collect()
}

fn match_route(pattern: &[RouteSegment], path: &[&str]) -> Option<HashMap<String, String>> {
    let mut params = HashMap::new();
    let mut pattern_idx = 0;
    let mut path_idx = 0;

    while pattern_idx < pattern.len() && path_idx < path.len() {
        match &pattern[pattern_idx] {
            RouteSegment::Exact(expected) => {
                if expected != path[path_idx] {
                    return None;
                }
                pattern_idx += 1;
                path_idx += 1;
            }
            RouteSegment::Param(name) => {
                params.insert(name.clone(), path[path_idx].to_string());
                pattern_idx += 1;
                path_idx += 1;
            }
            RouteSegment::Wildcard(name) => {
                let rest = path[path_idx..].join("/");
                params.insert(name.clone(), rest);
                return Some(params);
            }
        }
    }

    if pattern_idx == pattern.len() && path_idx == path.len() {
        Some(params)
    } else {
        None
    }
}

/// WASI HTTP Incoming Request bridge: converts WIT types and invokes package router.
pub fn handle_wasi_http(
    package: &Package,
    request: crate::bindings::wasi::http::types::IncomingRequest,
    response_out: crate::bindings::wasi::http::types::ResponseOutparam,
) {
    use crate::bindings::wasi::http::types::{
        Fields, IncomingBody, Method as WitMethod, OutgoingBody, OutgoingResponse, ResponseOutparam,
    };

    let method = match request.method() {
        WitMethod::Get => Method::Get,
        WitMethod::Post => Method::Post,
        WitMethod::Put => Method::Put,
        WitMethod::Delete => Method::Delete,
        WitMethod::Patch => Method::Patch,
        WitMethod::Head => Method::Head,
        WitMethod::Options => Method::Options,
        WitMethod::Other(s) => Method::Custom(s),
        _ => Method::Custom("UNKNOWN".to_string()),
    };

    let path_with_query = request.path_with_query().unwrap_or_default();
    let mut req = Request::new(method, path_with_query);

    let hdrs = request.headers();
    for (k, v) in hdrs.entries() {
        if let Ok(s) = String::from_utf8(v) {
            req.headers.append(k, s);
        }
    }

    if let Ok(incoming_body) = request.consume() {
        if let Ok(stream) = incoming_body.stream() {
            let mut buf = Vec::new();
            while let Ok(chunk) = stream.blocking_read(4096) {
                if chunk.is_empty() {
                    break;
                }
                buf.extend_from_slice(&chunk);
            }
            drop(stream);
            let _ = IncomingBody::finish(incoming_body);
            req.body = buf;
        } else {
            let _ = IncomingBody::finish(incoming_body);
        }
    }

    let resp = package.dispatch(req);

    let fields = Fields::new();
    for (k, vals) in resp.headers.iter() {
        for v in vals {
            let _ = fields.append(k, v.as_bytes());
        }
    }

    let out_resp = OutgoingResponse::new(fields);
    let _ = out_resp.set_status_code(resp.status);

    if let Ok(body) = out_resp.body() {
        ResponseOutparam::set(response_out, Ok(out_resp));
        if let Ok(stream) = body.write() {
            let mut remaining = resp.body.as_slice();
            while !remaining.is_empty() {
                let chunk_size = remaining.len().min(4096);
                let (chunk, rest) = remaining.split_at(chunk_size);
                if stream.blocking_write_and_flush(chunk).is_err() {
                    break;
                }
                remaining = rest;
            }
            drop(stream);
        }
        let _ = OutgoingBody::finish(body, None);
    }
}
