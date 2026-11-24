use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use crate::case::load_cases_from_path;
use crate::error::ContractError;
use dlabs_legacy::OwnershipMap;

/// Information on a single route from Laravel's `route:list --json`.
#[derive(Debug, Clone, Deserialize)]
pub struct LaravelRoute {
    pub method: String,
    pub uri: String,
    pub name: Option<String>,
    pub action: Option<String>,
}

/// Route coverage summary for a module.
#[derive(Debug, Clone)]
pub struct CoverageReport {
    pub module: String,
    pub total_routes: usize,
    pub covered_routes: Vec<CoveredRouteInfo>,
    pub uncovered_routes: Vec<LaravelRoute>,
}

#[derive(Debug, Clone)]
pub struct CoveredRouteInfo {
    pub method: String,
    pub uri: String,
    pub success_statuses: Vec<u16>,
    pub error_statuses: Vec<u16>,
    pub cases: Vec<String>,
}

impl CoverageReport {
    /// Prints a human-readable coverage summary table to stdout.
    pub fn print_summary(&self) {
        println!("============================================================");
        println!("Contract Route Coverage Report: module '{}'", self.module);
        println!("============================================================");
        println!(
            "Total module routes: {} | Covered: {} | Uncovered: {}",
            self.total_routes,
            self.covered_routes.len(),
            self.uncovered_routes.len()
        );
        let pct = if self.total_routes > 0 {
            (self.covered_routes.len() as f64 / self.total_routes as f64) * 100.0
        } else {
            100.0
        };
        println!("Coverage: {:.1}%", pct);
        println!();

        if !self.covered_routes.is_empty() {
            println!("Covered Routes:");
            for r in &self.covered_routes {
                let success_str = if r.success_statuses.is_empty() {
                    "none".to_string()
                } else {
                    format!("{:?}", r.success_statuses)
                };
                let error_str = if r.error_statuses.is_empty() {
                    "none".to_string()
                } else {
                    format!("{:?}", r.error_statuses)
                };
                println!(
                    "  [✓] {:<6} {:<40} (success: {}, errors: {})",
                    r.method, r.uri, success_str, error_str
                );
            }
            println!();
        }

        if !self.uncovered_routes.is_empty() {
            println!("Uncovered Routes:");
            for r in &self.uncovered_routes {
                println!("  [✗] {:<6} {}", r.method, r.uri);
            }
            println!();
        }
    }
}

/// Generates a route coverage report for a module.
pub fn generate_coverage_report(
    workspace_root: &Path,
    module: &str,
    cases_dir: Option<&Path>,
) -> Result<CoverageReport, ContractError> {
    // 1. Fetch routes from php artisan route:list --json
    let routes = fetch_laravel_routes(workspace_root)?;

    // 2. Load ownership map
    let ownership_path = workspace_root.join("crates/dlabs-legacy/ownership.toml");
    let ownership = OwnershipMap::from_file(&ownership_path)
        .map_err(|e| ContractError::General(format!("Failed to load ownership.toml: {e}")))?;

    // 3. Filter routes for module
    let module_routes = filter_routes_for_module(&routes, &ownership, module);

    // 4. Load test cases
    let test_dir = cases_dir.map(Path::to_path_buf).unwrap_or_else(|| {
        let direct = workspace_root.join("tests/contract").join(module);
        if direct.exists() {
            direct
        } else if module.starts_with("kernel") {
            workspace_root.join("tests/contract/kernel")
        } else {
            direct
        }
    });

    let cases = if test_dir.exists() {
        load_cases_from_path(&test_dir)?
    } else {
        Vec::new()
    };

    // 5. Match cases against routes
    let mut covered = Vec::new();
    let mut uncovered = Vec::new();

    for route in &module_routes {
        let route_methods: Vec<&str> = route.method.split('|').collect();
        let mut matched_cases = Vec::new();
        let mut success_statuses = HashSet::new();
        let mut error_statuses = HashSet::new();

        for (_, case) in &cases {
            let case_method = case.request.method.to_uppercase();
            let case_path = case
                .request
                .path
                .split('?')
                .next()
                .unwrap_or("")
                .trim_start_matches('/');
            let route_uri = route.uri.trim_start_matches('/');

            let method_matches = route_methods
                .iter()
                .any(|m| m.eq_ignore_ascii_case(&case_method));
            let path_matches = uris_match(route_uri, case_path);

            if method_matches && path_matches {
                matched_cases.push(case.name.clone());
                if (200..=299).contains(&case.expect.status) {
                    success_statuses.insert(case.expect.status);
                } else if (400..=599).contains(&case.expect.status) {
                    error_statuses.insert(case.expect.status);
                }
            }
        }

        if !matched_cases.is_empty() {
            let mut succ: Vec<u16> = success_statuses.into_iter().collect();
            succ.sort();
            let mut err: Vec<u16> = error_statuses.into_iter().collect();
            err.sort();
            covered.push(CoveredRouteInfo {
                method: route.method.clone(),
                uri: route.uri.clone(),
                success_statuses: succ,
                error_statuses: err,
                cases: matched_cases,
            });
        } else {
            uncovered.push(route.clone());
        }
    }

    Ok(CoverageReport {
        module: module.to_string(),
        total_routes: module_routes.len(),
        covered_routes: covered,
        uncovered_routes: uncovered,
    })
}

fn fetch_laravel_routes(workspace_root: &Path) -> Result<Vec<LaravelRoute>, ContractError> {
    let output = Command::new("php")
        .arg("artisan")
        .args(["route:list", "--json"])
        .current_dir(workspace_root)
        .output()?;

    if !output.status.success() {
        return Err(ContractError::General(format!(
            "php artisan route:list failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let routes: Vec<LaravelRoute> = serde_json::from_slice(&output.stdout)?;
    Ok(routes)
}

fn filter_routes_for_module(
    routes: &[LaravelRoute],
    ownership: &OwnershipMap,
    module_query: &str,
) -> Vec<LaravelRoute> {
    let mut matched = Vec::new();

    for route in routes {
        let uri = format!("/{}", route.uri.trim_start_matches('/'));
        let methods: Vec<&str> = route.method.split('|').collect();

        for method in methods {
            if method == "HEAD" {
                continue;
            }
            let res = ownership.resolve(method, &uri, &[]);
            let matches_query = if let Some(m) = &res.module_name {
                if module_query == "kernel" {
                    m.starts_with("kernel")
                } else {
                    m == module_query || m.ends_with(module_query)
                }
            } else {
                false
            };

            if matches_query
                && !matched
                    .iter()
                    .any(|r: &LaravelRoute| r.uri == route.uri && r.method == route.method)
            {
                matched.push(route.clone());
            }
        }
    }

    matched
}

fn uris_match(route_uri: &str, case_path: &str) -> bool {
    if route_uri == case_path {
        return true;
    }

    // Match route parameters like {slug} or {id}
    let route_parts: Vec<&str> = route_uri.split('/').collect();
    let case_parts: Vec<&str> = case_path.split('/').collect();

    if route_parts.len() != case_parts.len() {
        return false;
    }

    for (rp, cp) in route_parts.iter().zip(case_parts.iter()) {
        if rp.starts_with('{') && rp.ends_with('}') {
            continue;
        }
        if rp != cp {
            return false;
        }
    }

    true
}
