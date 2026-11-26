//! In-memory stateful conversation session for agent turns.

use crate::driver::AgentDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::types::{AgentEvent, Message, SessionConfig, TurnResult};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// An active stateful agent conversation session.
pub struct AgentSession {
    pub id: String,
    pub config: SessionConfig,
    pub history: Vec<Message>,
    pub driver: Arc<dyn AgentDriver>,
    pub permission_checker: Option<Arc<dyn PermissionChecker>>,
    pub last_used: Instant,
    active_cancel: Option<CancellationToken>,
}

impl std::fmt::Debug for AgentSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentSession")
            .field("id", &self.id)
            .field("config", &self.config)
            .field("history_len", &self.history.len())
            .field("last_used", &self.last_used)
            .finish_non_exhaustive()
    }
}

impl AgentSession {
    pub fn new(
        config: SessionConfig,
        driver: Arc<dyn AgentDriver>,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Self {
        let id = config.session_id.clone();
        Self {
            id,
            config,
            history: Vec::new(),
            driver,
            permission_checker,
            last_used: Instant::now(),
            active_cancel: None,
        }
    }
    pub fn refresh_config(&mut self, mut config: SessionConfig) {
        config.started |= self.config.started || !self.history.is_empty();
        self.config = config;
    }

    pub fn is_isolated(&self) -> bool {
        self.config.isolated
    }

    pub fn last_used(&self) -> Instant {
        self.last_used
    }

    pub fn history(&self) -> &[Message] {
        &self.history
    }

    /// Cancels any currently executing turn.
    pub fn cancel_active_turn(&mut self) {
        if let Some(ref cancel) = self.active_cancel {
            cancel.cancel();
            self.active_cancel = None;
        }
    }

    /// Initiates an asynchronous streaming chat turn.
    /// Returns a channel receiver of agent events and a cancellation token.
    pub async fn send_message(
        &mut self,
        prompt: &str,
    ) -> Result<(mpsc::Receiver<AgentEvent>, CancellationToken), AgentError> {
        self.cancel_active_turn();
        self.last_used = Instant::now();

        let cancel = CancellationToken::new();
        self.active_cancel = Some(cancel.clone());

        let (tx, rx) = mpsc::channel(128);

        let driver = self.driver.clone();
        let config = self.config.clone();
        let history = self.history.clone();
        let checker = self.permission_checker.clone();
        let prompt_string = prompt.to_string();
        let cancel_clone = cancel.clone();

        tokio::spawn(async move {
            let res = driver
                .run_turn(
                    &config,
                    &history,
                    &prompt_string,
                    tx.clone(),
                    cancel_clone,
                    checker,
                )
                .await;

            if let Err(e) = res {
                tracing::debug!("Agent turn terminated with: {e}");
            }
        });

        // Optimistically record the user prompt in session history
        self.history.push(Message::user_text(prompt));
        self.config.started = true;

        Ok((rx, cancel))
    }

    /// Executes a synchronous chat turn to completion.
    pub async fn run_turn_sync(&mut self, prompt: &str) -> Result<TurnResult, AgentError> {
        self.cancel_active_turn();
        self.last_used = Instant::now();

        let cancel = CancellationToken::new();
        self.active_cancel = Some(cancel.clone());

        let (tx, mut rx) = mpsc::channel(128);

        let driver = self.driver.clone();
        let config = self.config.clone();
        let history = self.history.clone();
        let checker = self.permission_checker.clone();

        // Drain background events so channel buffer doesn't stall
        let drain_handle = tokio::spawn(async move {
            while rx.recv().await.is_some() {}
        });

        let result = driver
            .run_turn(
                &config,
                &history,
                prompt,
                tx,
                cancel,
                checker,
            )
            .await;

        let _ = drain_handle.await;
        self.active_cancel = None;

        match result {
            Ok(ref turn_res) => {
                self.history.push(Message::user_text(prompt));
                self.history.push(Message::assistant_text(&turn_res.reply));
                self.config.started = true;
                result
            }
            Err(e) => Err(e),
        }
    }
}
