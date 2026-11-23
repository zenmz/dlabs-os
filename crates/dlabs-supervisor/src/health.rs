//! Health checking via HTTP GET or TCP connect probes.

use crate::error::SupervisorError;
use std::time::Duration;
use tokio::net::TcpStream;

/// Type of health probe to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthCheck {
    /// HTTP GET probe against a loopback URL.
    Http { url: String, timeout: Duration },
    /// TCP connect probe against an IP:port address.
    Tcp { addr: String, timeout: Duration },
}

impl HealthCheck {
    /// Constructs an HTTP health probe.
    pub fn http(url: impl Into<String>, timeout: Duration) -> Self {
        Self::Http {
            url: url.into(),
            timeout,
        }
    }

    /// Constructs a TCP health probe.
    pub fn tcp(addr: impl Into<String>, timeout: Duration) -> Self {
        Self::Tcp {
            addr: addr.into(),
            timeout,
        }
    }

    /// Returns the probe timeout.
    pub fn timeout(&self) -> Duration {
        match self {
            HealthCheck::Http { timeout, .. } | HealthCheck::Tcp { timeout, .. } => *timeout,
        }
    }

    /// Executes the health check asynchronously.
    pub async fn check(&self) -> Result<(), SupervisorError> {
        match self {
            HealthCheck::Http { url, timeout } => {
                let client = reqwest::Client::builder()
                    .timeout(*timeout)
                    .no_proxy()
                    .build()
                    .map_err(|e| SupervisorError::HealthCheckFailed(e.to_string()))?;

                let res = client
                    .get(url)
                    .send()
                    .await
                    .map_err(|e| SupervisorError::HealthCheckFailed(e.to_string()))?;

                if res.status().is_success() || res.status().is_redirection() {
                    Ok(())
                } else {
                    Err(SupervisorError::HealthCheckFailed(format!(
                        "HTTP status {}",
                        res.status()
                    )))
                }
            }
            HealthCheck::Tcp { addr, timeout } => {
                tokio::time::timeout(*timeout, TcpStream::connect(addr))
                    .await
                    .map_err(|_| {
                        SupervisorError::HealthCheckFailed("TCP connect timed out".to_string())
                    })?
                    .map_err(|e| SupervisorError::HealthCheckFailed(e.to_string()))?;
                Ok(())
            }
        }
    }

    /// Polls the health check at `poll_interval` until it succeeds or `max_wait` elapses.
    pub async fn wait_until_healthy(
        &self,
        poll_interval: Duration,
        max_wait: Duration,
    ) -> Result<(), SupervisorError> {
        let start = tokio::time::Instant::now();
        let mut last_err = None;

        while start.elapsed() < max_wait {
            match self.check().await {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = Some(err);
                    tokio::time::sleep(poll_interval).await;
                }
            }
        }

        let err_detail = last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Unknown timeout".to_string());
        Err(SupervisorError::HealthCheckFailed(format!(
            "Health check timed out after {max_wait:?}: {err_detail}"
        )))
    }
}
