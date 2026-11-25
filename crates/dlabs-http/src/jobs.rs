//! Admin view for background jobs (`GET /_core/jobs`).

use crate::router::AppState;
use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_jobs::{JobQueue, init_jobs_table};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct JobsQuery {
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

pub async fn jobs_admin_handler(
    State(state): State<AppState>,
    Query(query): Query<JobsQuery>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt else {
        return (
            StatusCode::OK,
            Json(json!({
                "jobs": [],
                "total": 0,
                "pending": 0,
                "reserved": 0,
                "completed": 0,
                "failed": 0,
            })),
        )
            .into_response();
    };

    let _ = init_jobs_table(&pool).await;
    let queue = JobQueue::new(pool);

    let limit = query.limit.unwrap_or(50).min(500);
    let offset = query.offset.unwrap_or(0);

    let jobs = queue.list_jobs(limit, offset).await.unwrap_or_default();
    let stats = queue.get_stats().await.unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "jobs": jobs,
            "total": stats.total,
            "pending": stats.pending,
            "reserved": stats.reserved,
            "completed": stats.completed,
            "failed": stats.failed,
            "limit": limit,
            "offset": offset,
        })),
    )
        .into_response()
}
