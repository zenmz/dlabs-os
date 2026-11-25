use dlabs_realtime::Broadcaster;
use tracing::info;

/// Publish an event to a broadcast channel.
pub async fn realtime_publish(
    broadcaster: &Broadcaster,
    channel: &str,
    event: &str,
    payload_json: &str,
) -> Result<(), String> {
    broadcaster
        .broadcast_raw(channel, event, payload_json, None)
        .await;
    info!(channel = %channel, event = %event, "Published realtime event");
    Ok(())
}
