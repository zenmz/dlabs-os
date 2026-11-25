//! Event broadcasting to subscribed WebSocket sessions.

use crate::state::RealtimeState;
use axum::extract::ws::Message;
use serde_json::{json, Value};
use tracing::debug;

#[derive(Clone, Debug)]
pub struct Broadcaster {
    pub state: RealtimeState,
}

impl Broadcaster {
    #[must_use]
    pub fn new(state: RealtimeState) -> Self {
        Self { state }
    }

    /// Broadcasts an event with arbitrary JSON data to a channel.
    pub async fn broadcast(
        &self,
        channel: &str,
        event: &str,
        data: &Value,
        exclude_socket_id: Option<&str>,
    ) -> usize {
        let data_str = if let Value::String(s) = data {
            s.clone()
        } else {
            serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string())
        };
        self.broadcast_raw(channel, event, &data_str, exclude_socket_id)
            .await
    }

    /// Broadcasts an event with a pre-serialized string payload to a channel.
    pub async fn broadcast_raw(
        &self,
        channel: &str,
        event: &str,
        data_str: &str,
        exclude_socket_id: Option<&str>,
    ) -> usize {
        let frame = json!({
            "event": event,
            "channel": channel,
            "data": data_str,
        });
        let frame_text = serde_json::to_string(&frame).unwrap_or_default();

        let subs = self.state.channel_subscribers.read().await;
        let Some(sockets) = subs.get(channel) else {
            return 0;
        };

        let sess = self.state.sessions.read().await;
        let mut count = 0;

        for socket_id in sockets {
            if let Some(excluded) = exclude_socket_id
                && socket_id == excluded
            {
                continue;
            }

            if let Some(session) = sess.get(socket_id)
                && session
                    .sender
                    .send(Message::Text(frame_text.clone().into()))
                    .is_ok()
            {
                count += 1;
            }
        }

        debug!(channel = %channel, event = %event, recipients = count, "Event broadcasted");
        count
    }
}
