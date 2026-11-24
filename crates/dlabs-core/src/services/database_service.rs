use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseProvisionResult {
    pub db_name: String,
    pub db_user: String,
    pub password: String,
    pub engine: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Clone)]
pub struct DatabaseService {
    databases: Arc<RwLock<HashMap<String, DatabaseProvisionResult>>>,
}

impl Default for DatabaseService {
    fn default() -> Self {
        Self::new()
    }
}

impl DatabaseService {
    pub const ENGINES: [&'static str; 3] = ["mariadb", "pgsql", "sqlite"];

    pub fn new() -> Self {
        Self {
            databases: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn normalize_engine(&self, engine: &str) -> String {
        let e = engine.trim().to_lowercase();
        if e == "postgres" || e == "postgresql" || e == "pgsql" {
            "pgsql".to_string()
        } else if e == "mysql" || e == "mariadb" {
            "mariadb".to_string()
        } else if e == "sqlite" {
            "sqlite".to_string()
        } else {
            "mariadb".to_string()
        }
    }

    pub fn sanitize(&self, name: &str) -> String {
        let filtered: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        if filtered.is_empty() {
            "dlabs_db".to_string()
        } else {
            filtered
        }
    }

    pub fn default_port(&self, engine: &str) -> u16 {
        match engine {
            "pgsql" => 5432,
            "sqlite" => 0,
            _ => 3306,
        }
    }

    pub fn create_named(
        &self,
        engine: &str,
        db_name: &str,
        db_user: &str,
    ) -> DatabaseProvisionResult {
        let norm_engine = self.normalize_engine(engine);
        let s_name = self.sanitize(db_name);
        let s_user = self.sanitize(db_user);
        let password = uuid::Uuid::new_v4().to_string().replace('-', "")[..16].to_string();
        let port = self.default_port(&norm_engine);
        let host = "127.0.0.1".to_string();

        let result = DatabaseProvisionResult {
            db_name: s_name.clone(),
            db_user: s_user,
            password,
            engine: norm_engine,
            host,
            port,
        };

        if let Ok(mut g) = self.databases.write() {
            g.insert(s_name, result.clone());
        }

        result
    }

    pub fn create_for_project(
        &self,
        project_slug: &str,
        engine: Option<&str>,
    ) -> DatabaseProvisionResult {
        let eng = engine.unwrap_or("mariadb");
        let db_name = self.sanitize(project_slug);
        let db_user = format!("{db_name}_usr");
        self.create_named(eng, &db_name, &db_user)
    }

    pub fn get_database(&self, db_name: &str) -> Option<DatabaseProvisionResult> {
        self.databases.read().ok().and_then(|g| g.get(db_name).cloned())
    }

    pub fn list_databases(&self) -> Vec<DatabaseProvisionResult> {
        self.databases.read().map(|g| g.values().cloned().collect()).unwrap_or_default()
    }
}
