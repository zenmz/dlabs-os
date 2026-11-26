//! Periodic housekeeping: retries, expiry, stuck decisions, unsent replies, thread wall clocks, and log retention.

use crate::AgentMesh;
use crate::error::MeshResult;
use crate::support::db_time;
use futures_util::future::BoxFuture;
use std::sync::Arc;
use std::time::Duration;

pub const SWEEP_EVERY: Duration = Duration::from_secs(60);
pub const DEAD_LETTER_DAYS: i64 = 30;

type Step<'a> = (&'static str, BoxFuture<'a, MeshResult<i64>>);

fn count<'a, T: TryInto<i64> + Send + 'a>(f: impl Future<Output = MeshResult<T>> + Send + 'a) -> BoxFuture<'a, MeshResult<i64>> {
    Box::pin(async move { Ok(f.await?.try_into().unwrap_or(i64::MAX)) })
}

impl AgentMesh {
    /// One sweep; a failing step reports `-1` and the others still run.
    pub async fn sweep(&self) -> Vec<(&'static str, i64)> {
        let dead_letter_cutoff = db_time(chrono::Utc::now() - chrono::Duration::days(DEAD_LETTER_DAYS));
        let steps: Vec<Step<'_>> = vec![
            ("recovered", count(self.recover_stuck(10))),
            ("expired", count(self.expire_pending())),
            ("retried_reads", count(self.retry_queued(20))),
            ("retried_actions", count(self.retry_approved(20))),
            ("waits_expired", count(async { Ok(self.expire_waiting_reads(50).await? + self.expire_waiting_actions(50).await?) })),
            (
                "async_expired",
                count(async {
                    Ok(self.expire_async().await? + self.registry.expire_local(&self.pool).await? + self.client_expire_outbound(100).await?)
                }),
            ),
            ("resent", count(self.resend_unsent(50))),
            ("threads_closed", count(self.threads_close_expired())),
            ("held_turns", count(self.sweep_held())),
            ("handovers_expired", count(self.tasks_expire_handovers())),
            ("cards_announced", count(async { Ok(i64::from(self.announce_if_changed().await?)) })),
            ("tokens_pruned", count(async { Ok(self.token_prune().await? + self.scoped_token_prune().await?) })),
            ("audit_pruned", count(self.audit_prune(90, 100_000))),
            (
                // parked mailbox items are for diagnosis, not an archive
                "dead_letters_pruned",
                count(async {
                    Ok(sqlx::query("DELETE FROM p2p_mailbox_dead_letters WHERE parked_at < ?")
                        .bind(&dead_letter_cutoff)
                        .execute(self.pool.inner())
                        .await?
                        .rows_affected())
                }),
            ),
        ];
        let mut counts = Vec::with_capacity(steps.len());
        for (name, step) in steps {
            let n = match step.await {
                Ok(n) => n,
                Err(error) => {
                    tracing::warn!(step = name, %error, "agent mesh sweep step failed");
                    -1
                }
            };
            counts.push((name, n));
        }
        counts
    }

    /// Runs the sweeper every `SWEEP_EVERY` until the task is aborted.
    #[must_use]
    pub fn spawn_sweeper(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let mesh = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(SWEEP_EVERY);
            loop {
                ticker.tick().await;
                let counts = mesh.sweep().await;
                if counts.iter().any(|(_, n)| *n != 0) {
                    tracing::debug!(?counts, "agent mesh sweep");
                }
            }
        })
    }
}
