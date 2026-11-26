use dlabs_events::{CustomEvent, EventBus};
use dlabs_jobs::{EnqueueOptions, JobQueue};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::info;

/// Publish an event onto the system event bus.
pub async fn bus_publish(
    bus: &EventBus,
    slug: &str,
    event: &str,
    payload_json: &str,
) -> Result<(), String> {
    let full_event_name = if event.starts_with(slug) {
        event.to_string()
    } else {
        format!("{slug}.{event}")
    };

    let payload: serde_json::Value = serde_json::from_str(payload_json)
        .unwrap_or_else(|_| serde_json::json!({ "raw": payload_json }));

    bus.publish(CustomEvent {
        name: full_event_name.clone(),
        payload,
    })
    .await;

    info!(event = %full_event_name, "Published bus event");
    Ok(())
}

/// Enqueue an asynchronous background job.
pub async fn bus_enqueue(
    queue: Option<&JobQueue>,
    slug: &str,
    job: &str,
    payload_json: &str,
    delay_seconds: Option<u64>,
) -> Result<String, String> {
    let full_job_name = crate::dispatch::package_job_type(slug, job);

    if let Some(q) = queue {
        let (unique_key, cleaned_payload) = match serde_json::from_str::<serde_json::Value>(payload_json) {
            Ok(serde_json::Value::Object(mut obj)) => {
                let key = obj
                    .remove("_unique_key")
                    .and_then(|k| k.as_str().map(str::to_string))
                    .filter(|k| !k.is_empty())
                    // Unique keys share one global column, so namespace them per package.
                    .map(|k| format!("{slug}:{k}"));
                (key, serde_json::Value::Object(obj).to_string())
            }
            _ => (None, payload_json.to_string()),
        };
        let opts = EnqueueOptions {
            delay_seconds,
            unique_key,
            ..Default::default()
        };
        let job_id = q
            .enqueue(&full_job_name, &cleaned_payload, opts)
            .await
            .map_err(|e| format!("Failed to enqueue job: {e}"))?;

        let id_str = job_id.unwrap_or(0).to_string();
        info!(job = %full_job_name, job_id = %id_str, "Enqueued background job");
        Ok(id_str)
    } else {
        let fallback_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .to_string();
        info!(job = %full_job_name, job_id = %fallback_id, "Enqueued background job (memory queue)");
        Ok(fallback_id)
    }
}
