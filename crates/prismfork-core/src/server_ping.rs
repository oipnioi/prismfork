// SPDX-License-Identifier: GPL-3.0-only
//! Bounded async Minecraft Server List Ping (SLP) + TCP reachability probe.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPingResult {
    pub host: String,
    pub port: u16,
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub motd: Option<String>,
    pub players_online: Option<i64>,
    pub players_max: Option<i64>,
    pub version: Option<String>,
}

fn encode_varint(mut value: i32, out: &mut Vec<u8>) {
    loop {
        let mut temp = (value & 0x7f) as u8;
        value = ((value as u32) >> 7) as i32;
        if value != 0 {
            temp |= 0x80;
        }
        out.push(temp);
        if value == 0 {
            break;
        }
    }
}

async fn read_varint<R: AsyncReadExt + Unpin>(reader: &mut R) -> Option<i32> {
    let mut num_read = 0usize;
    let mut result = 0i32;
    loop {
        let mut b = [0u8; 1];
        reader.read_exact(&mut b).await.ok()?;
        let val = (b[0] & 0x7f) as i32;
        result |= val << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return None;
        }
        if (b[0] & 0x80) == 0 {
            return Some(result);
        }
    }
}

fn extract_motd(desc: &Value) -> Option<String> {
    if let Some(s) = desc.as_str() {
        return Some(s.to_string());
    }
    let mut out = String::new();
    if let Some(t) = desc.get("text").and_then(Value::as_str) {
        out.push_str(t);
    }
    if let Some(arr) = desc.get("extra").and_then(Value::as_array) {
        for item in arr {
            if let Some(part) = extract_motd(item) {
                out.push_str(&part);
            }
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

pub fn parse_slp_status_json(json: &str) -> (Option<String>, Option<i64>, Option<i64>, Option<String>) {
    let Ok(doc) = serde_json::from_str::<Value>(json) else {
        return (None, None, None, None);
    };
    let motd = doc.get("description").and_then(extract_motd);
    let players_online = doc.get("players").and_then(|p| p.get("online")).and_then(Value::as_i64);
    let players_max = doc.get("players").and_then(|p| p.get("max")).and_then(Value::as_i64);
    let version = doc.get("version").and_then(|v| v.get("name")).and_then(Value::as_str).map(ToString::to_string);
    (motd, players_online, players_max, version)
}

async fn perform_slp(stream: &mut TcpStream, host: &str, port: u16) -> Option<String> {
    // Handshake packet (ID 0x00, protocol 765, next_state = 1 status)
    let mut payload = Vec::new();
    encode_varint(0x00, &mut payload);
    encode_varint(765, &mut payload);
    encode_varint(host.len() as i32, &mut payload);
    payload.extend_from_slice(host.as_bytes());
    payload.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut payload);

    let mut packet = Vec::new();
    encode_varint(payload.len() as i32, &mut packet);
    packet.extend_from_slice(&payload);
    // Status Request packet (length 1, ID 0x00)
    packet.extend_from_slice(&[0x01, 0x00]);
    stream.write_all(&packet).await.ok()?;
    stream.flush().await.ok()?;

    let _pkt_len = read_varint(stream).await?;
    let pkt_id = read_varint(stream).await?;
    if pkt_id != 0x00 {
        return None;
    }
    let json_len = read_varint(stream).await?;
    if !(1..=1_048_576).contains(&json_len) {
        return None;
    }
    let mut json_buf = vec![0u8; json_len as usize];
    stream.read_exact(&mut json_buf).await.ok()?;
    Some(String::from_utf8_lossy(&json_buf).to_string())
}

/// Probes `host:port` via Minecraft SLP with strict timeout and TCP fallback.
pub async fn ping_server(host: &str, port: u16, timeout_ms: u64) -> ServerPingResult {
    let clean_host = host.trim();
    if clean_host.is_empty() || port == 0 {
        return ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: false,
            latency_ms: None,
            motd: None,
            players_online: None,
            players_max: None,
            version: None,
        };
    }

    let timeout = Duration::from_millis(timeout_ms.clamp(250, 10_000));
    let start = Instant::now();
    let res = tokio::time::timeout(timeout, async {
        let mut stream = TcpStream::connect((clean_host, port)).await.ok()?;
        let latency = start.elapsed().as_millis() as u64;
        let json = perform_slp(&mut stream, clean_host, port).await;
        Some((latency, json))
    })
    .await;

    match res {
        Ok(Some((latency, Some(json)))) => {
            let (motd, players_online, players_max, version) = parse_slp_status_json(&json);
            ServerPingResult {
                host: clean_host.to_string(),
                port,
                online: true,
                latency_ms: Some(latency),
                motd,
                players_online,
                players_max,
                version,
            }
        }
        Ok(Some((latency, None))) => ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: true,
            latency_ms: Some(latency),
            motd: None,
            players_online: None,
            players_max: None,
            version: None,
        },
        _ => ServerPingResult {
            host: clean_host.to_string(),
            port,
            online: false,
            latency_ms: None,
            motd: None,
            players_online: None,
            players_max: None,
            version: None,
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

    #[test]
    fn encodes_varint_and_parses_slp_json() {
        let mut v = Vec::new();
        encode_varint(300, &mut v);
        assert_eq!(v, vec![0xac, 0x02]);
        let (motd, on, max, ver) = parse_slp_status_json(
            r#"{"version":{"name":"1.21.4"},"players":{"max":20,"online":3},"description":{"text":"Hello ","extra":[{"text":"World"}]}}"#,
        );
        assert_eq!(motd.as_deref(), Some("Hello World"));
        assert_eq!(on, Some(3));
        assert_eq!(max, Some(20));
        assert_eq!(ver.as_deref(), Some("1.21.4"));
    }
}
