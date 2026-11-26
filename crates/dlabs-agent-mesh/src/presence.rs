//! Presence from core, no package needed. Precedence: away (screen locked or stale activity) > the owner's manual
//! status while it has not expired > the calendar's current block > online. `offline` is never produced here.

use crate::AgentMesh;
use crate::error::{AgentMeshError, MeshResult};
use crate::support::{iso8601, parse_db_time};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

pub const STATES: [&str; 4] = ["online", "away", "busy", "focus"];
const MANUAL_KEY: &str = "agent_mesh_manual_status";
const DESKTOP_PRESENCE_KEY: &str = "desktop_presence";
const AWAY_AFTER_SECS: i64 = 1800;

/// An ISO-8601 time with an offset (or a date) as UTC.
#[must_use]
pub fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| parse_db_time(value))
        .or_else(|| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc()))
}

impl AgentMesh {
    async fn setting(&self, key: &str) -> MeshResult<Option<Value>> {
        let raw: Option<Option<String>> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(self.pool.inner())
            .await?;
        Ok(raw.flatten().and_then(|r| serde_json::from_str(&r).ok()))
    }

    /// Upserts a JSON value in core `settings`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn put_setting(&self, key: &str, value: &Value) -> MeshResult<()> {
        sqlx::query(
            "INSERT INTO settings (key, value, created_at, updated_at) VALUES (?, ?, datetime('now'), datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value.to_string())
        .execute(self.pool.inner())
        .await?;
        Ok(())
    }

    /// A JSON setting, `{}` when absent.
    ///
    /// # Errors
    /// Database failures.
    pub async fn json_setting(&self, key: &str) -> MeshResult<Value> {
        Ok(self.setting(key).await?.unwrap_or_else(|| json!({})))
    }

    /// The screen is locked, or the desktop reported no activity for 30 minutes.
    ///
    /// # Errors
    /// Database failures.
    pub async fn is_away(&self) -> MeshResult<bool> {
        let presence = self.setting(DESKTOP_PRESENCE_KEY).await?.unwrap_or(Value::Null);
        if presence["state"] == "locked" {
            return Ok(true);
        }
        let at = presence["at"].as_i64().unwrap_or(0);
        Ok(at == 0 || Utc::now().timestamp() - at > AWAY_AFTER_SECS)
    }

    /// # Errors
    /// Database failures.
    pub async fn presence_current(&self) -> MeshResult<&'static str> {
        if self.is_away().await? {
            return Ok("away");
        }
        if let Some(manual) = self.presence_manual().await? {
            return Ok(STATES.into_iter().find(|s| manual["status"] == *s).unwrap_or("online"));
        }
        let block = self.calendar_block().await;
        Ok(STATES.into_iter().find(|s| block["state"] == *s).unwrap_or("online"))
    }

    /// `{status, until}` while the manual status has not expired.
    ///
    /// # Errors
    /// Database failures.
    pub async fn presence_manual(&self) -> MeshResult<Option<Value>> {
        let value = self.setting(MANUAL_KEY).await?.unwrap_or(Value::Null);
        let Some(status) = value["status"].as_str().filter(|s| STATES.contains(s)) else { return Ok(None) };
        let until = match &value["until"] {
            Value::Null => None,
            Value::String(s) => match parse_time(s) {
                Some(at) if at > Utc::now() => Some(s.clone()),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        Ok(Some(json!({ "status": status, "until": until })))
    }

    /// # Errors
    /// `Invalid` for an unknown status.
    pub async fn presence_set_manual(&self, status: &str, until: Option<DateTime<Utc>>) -> MeshResult<()> {
        if !STATES.contains(&status) {
            return Err(AgentMeshError::Invalid(format!("Unknown presence status {status}.")));
        }
        self.put_setting(MANUAL_KEY, &json!({ "status": status, "until": until.map(iso8601) })).await
    }

    /// # Errors
    /// Database failures.
    pub async fn presence_clear_manual(&self) -> MeshResult<()> {
        sqlx::query("DELETE FROM settings WHERE key = ?").bind(MANUAL_KEY).execute(self.pool.inner()).await?;
        Ok(())
    }
    /// Focus is the manual `focus` status, or a calendar `focus` block when no manual status is active.
    ///
    /// # Errors
    /// Database failures.
    pub async fn in_focus(&self) -> MeshResult<bool> {
        if let Some(manual) = self.presence_manual().await? {
            return Ok(manual["status"] == "focus");
        }
        Ok(self.calendar_block().await["state"] == "focus")
    }

    /// `{presence, manual, calendar}` as the owner UI reads it.
    ///
    /// # Errors
    /// Database failures.
    pub async fn presence_view(&self) -> MeshResult<Value> {
        Ok(json!({
            "presence": self.presence_current().await?,
            "manual": self.presence_manual().await?,
            "calendar": self.calendar_block().await,
        }))
    }
}
