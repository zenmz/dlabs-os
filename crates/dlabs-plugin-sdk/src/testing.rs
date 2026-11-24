use crate::http::{Method, Request, Response, Router};
use crate::package::Package;
use serde::Serialize;

/// In-memory testing client for package router and handlers.
#[derive(Debug, Clone)]
pub struct TestClient {
    router: Router,
}

impl TestClient {
    pub fn new(router: Router) -> Self {
        Self { router }
    }

    pub fn from_package(pkg: &Package) -> Self {
        Self::new(pkg.get_router().clone())
    }

    pub fn dispatch(&self, req: Request) -> Response {
        self.router.dispatch(req)
    }

    pub fn get(&self, path: impl Into<String>) -> Response {
        self.router.dispatch(Request::new(Method::Get, path))
    }

    pub fn post(&self, path: impl Into<String>, body: impl Into<Vec<u8>>) -> Response {
        let mut req = Request::new(Method::Post, path);
        req.body = body.into();
        self.router.dispatch(req)
    }

    pub fn post_json<T: Serialize>(&self, path: impl Into<String>, body: &T) -> Response {
        let mut req = Request::new(Method::Post, path);
        req.headers.set("content-type", "application/json");
        req.body = serde_json::to_vec(body).unwrap_or_default();
        self.router.dispatch(req)
    }
}

// ==========================================
// FULL HOST TESTING HARNESS (Wasmtime)
// ==========================================
#[cfg(all(not(target_arch = "wasm32"), feature = "testing"))]
pub mod host {
    use dlabs_plugin_host::permissions::PackagePermissions;
    use dlabs_plugin_host::{
        CompileCache, HostEngine, PackageLimits, PluginHostManager, plugin_router,
    };
    use http_body_util::BodyExt;
    use std::path::Path;
    use std::sync::Arc;
    use tempfile::TempDir;
    use tower::ServiceExt;

    #[derive(Debug)]
    pub struct TestHost {
        pub manager: Arc<PluginHostManager>,
        pub router: axum::Router,
        pub slug: String,
        pub temp_dir: TempDir,
    }

    impl TestHost {
        pub async fn from_wasm_bytes(
            slug: &str,
            wasm_bytes: &[u8],
            permissions: PackagePermissions,
        ) -> Result<Self, String> {
            let temp_dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let engine = Arc::new(HostEngine::new().map_err(|e| e.to_string())?);
            let cache = Arc::new(CompileCache::new(temp_dir.path()));
            let manager = Arc::new(PluginHostManager::new(engine, cache));

            manager
                .load_package_with_options(
                    slug,
                    "0.1.0",
                    wasm_bytes,
                    Some(PackageLimits::default()),
                    Some(permissions),
                    None,
                )
                .await
                .map_err(|e| e.to_string())?;

            let router = plugin_router(manager.clone());

            Ok(Self {
                manager,
                router,
                slug: slug.to_string(),
                temp_dir,
            })
        }

        pub async fn from_wasm_file(
            slug: &str,
            wasm_path: &Path,
            permissions: PackagePermissions,
        ) -> Result<Self, String> {
            let bytes = tokio::fs::read(wasm_path)
                .await
                .map_err(|e| e.to_string())?;
            Self::from_wasm_bytes(slug, &bytes, permissions).await
        }

        pub async fn get(&self, path: &str) -> Result<(u16, Vec<u8>), String> {
            let clean_path = path.trim_start_matches('/');
            let uri = format!("/{}/{}", self.slug, clean_path);

            let req = axum::http::Request::builder()
                .method("GET")
                .uri(uri)
                .header("host", "localhost")
                .body(axum::body::Body::empty())
                .map_err(|e| e.to_string())?;

            let resp = self
                .router
                .clone()
                .oneshot(req)
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let body_bytes = resp
                .into_body()
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes()
                .to_vec();

            Ok((status, body_bytes))
        }

        pub async fn post_json(
            &self,
            path: &str,
            val: &serde_json::Value,
        ) -> Result<(u16, Vec<u8>), String> {
            let clean_path = path.trim_start_matches('/');
            let uri = format!("/{}/{}", self.slug, clean_path);

            let body_bytes = serde_json::to_vec(val).map_err(|e| e.to_string())?;
            let req = axum::http::Request::builder()
                .method("POST")
                .uri(uri)
                .header("host", "localhost")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body_bytes))
                .map_err(|e| e.to_string())?;

            let resp = self
                .router
                .clone()
                .oneshot(req)
                .await
                .map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let body = resp
                .into_body()
                .collect()
                .await
                .map_err(|e| e.to_string())?
                .to_bytes()
                .to_vec();

            Ok((status, body))
        }
    }
}
