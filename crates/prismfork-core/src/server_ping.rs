// SPDX-License-Identifier: GPL-3.0-only
//! Bounded async TCP reachability & latency probe for Minecraft servers.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPingResult {
    pub host: String,
    pub port: u16,
    pub online: bool,
    pub latency_ms: Option<u64>,
}

/// Probes `host:port` with a strict timeout (default 2s) and never blocks the caller.
pub async fn ping_server(host: &str, port: u16, timeout_ms: u64) -> ServerPingResult {
    let clean_host = host.trim();
    if clean_host.is_empty() || port == 0 {
        return ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: false,
            latency_ms: None,
        };
    }

    let timeout = Duration::from_millis(timeout_ms.clamp(250, 10_000));
    let start = Instant::now();
    let res = tokio::time::timeout(timeout, TcpStream::connect((clean_host, port))).await;

    match res {
        Ok(Ok(_stream)) => ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: true,
            latency_ms: Some(start.elapsed().as_millis() as u64),
        },
        _ => ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: false,
            latency_ms: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_empty_host_or_zero_port() {
        assert!(!ping_server("", 25565, 500).await.online);
        assert!(!ping_server("127.0.0.1", 0, 500).await.online);
    }
}
