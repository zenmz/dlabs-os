//! In-memory state and connection management for Pusher realtime connections.

use crate::config::RealtimeConfig;
use axum::extract::ws::Message;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

pub struct SocketSession {
    pub socket_id: String,
    pub sender: mpsc::UnboundedSender<Message>,
    pub channels: HashSet<String>,
}

impl std::fmt::Debug for SocketSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SocketSession")
            .field("socket_id", &self.socket_id)
            .field("channels", &self.channels)
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct RealtimeState {
    pub config: RealtimeConfig,
    pub sessions: Arc<RwLock<HashMap<String, SocketSession>>>,
    pub channel_subscribers: Arc<RwLock<HashMap<String, HashSet<String>>>>,
}

impl RealtimeState {
    #[must_use]
    pub fn new(config: RealtimeConfig) -> Self {
        Self {
            config,
            sessions: Arc::new(RwLock::new(HashMap::new())),
            channel_subscribers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Subscribes a socket to a channel.
    pub async fn subscribe_channel(&self, socket_id: &str, channel: &str) {
        let mut subs = self.channel_subscribers.write().await;
        subs.entry(channel.to_string())
            .or_default()
            .insert(socket_id.to_string());

        let mut sess = self.sessions.write().await;
        if let Some(session) = sess.get_mut(socket_id) {
            session.channels.insert(channel.to_string());
        }
    }

    /// Unsubscribes a socket from a channel.
    pub async fn unsubscribe_channel(&self, socket_id: &str, channel: &str) {
        let mut subs = self.channel_subscribers.write().await;
        if let Some(sockets) = subs.get_mut(channel) {
            sockets.remove(socket_id);
            if sockets.is_empty() {
                subs.remove(channel);
            }
        }

        let mut sess = self.sessions.write().await;
        if let Some(session) = sess.get_mut(socket_id) {
            session.channels.remove(channel);
        }
    }

    /// Cleans up when a socket connection terminates.
    pub async fn remove_connection(&self, socket_id: &str) {
        let mut sess = self.sessions.write().await;
        if let Some(session) = sess.remove(socket_id) {
            let mut subs = self.channel_subscribers.write().await;
            for ch in session.channels {
                if let Some(sockets) = subs.get_mut(&ch) {
                    sockets.remove(socket_id);
                    if sockets.is_empty() {
                        subs.remove(&ch);
                    }
                }
            }
        }
    }
}
