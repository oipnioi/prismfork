// SPDX-License-Identifier: GPL-3.0-only
//! Tail-seeking Co-op LAN Share detector for `e4mc` (`*.e4mc.link`) addresses.
//!
//! Reads at most the last 64 KiB of `logs/latest.log` asynchronously and ignores
//! `[CHAT]` lines to prevent chat spoofing.

use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

const TAIL_BYTES: u64 = 64 * 1024;

/// Extracts a valid `*.e4mc.link` hostname from a non-chat log chunk.
pub fn extract_e4mc_link(log_tail: &str) -> Option<String> {
    for line in log_tail.lines().rev() {
        if line.contains("[CHAT]") || line.contains("<") && line.contains("> ") {
            continue;
        }
        for token in line.split_whitespace() {
            let cleaned = token
                .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
            if let Some(sub) = cleaned.strip_suffix(".e4mc.link") {
                let valid = !sub.is_empty()
                    && sub.len() <= 63
                    && sub
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
                if valid {
                    return Some(cleaned.to_string());
                }
            }
        }
    }
    None
}

/// Checks whether an `e4mc` mod `.jar` is currently installed and enabled.
pub fn is_e4mc_installed(instance_dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(instance_dir.join("mods")) else {
        return false;
    };
    entries.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        name.contains("e4mc") && name.ends_with(".jar")
    })
}

/// Tail-reads `log_path` asynchronously and returns the latest `*.e4mc.link` address if found.
pub async fn scan_latest_log_for_coop_link(log_path: &Path) -> Option<String> {
    let mut file = tokio::fs::File::open(log_path).await.ok()?;
    let len = file.metadata().await.ok()?.len();
    let start = len.saturating_sub(TAIL_BYTES);
    file.seek(std::io::SeekFrom::Start(start)).await.ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut buf).await.ok()?;
    let text = String::from_utf8_lossy(&buf);
    extract_e4mc_link(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_valid_e4mc_link_and_ignores_chat() {
        let log = "[12:00:00] [Server thread/INFO]: Local game hosted on domain [abc-123.e4mc.link]\n\
                   [12:00:05] [Render thread/INFO]: [CHAT] <Steve> join fake.e4mc.link\n";
        assert_eq!(extract_e4mc_link(log).as_deref(), Some("abc-123.e4mc.link"));
    }

    #[test]
    fn returns_none_when_only_chat_has_link() {
        let log = "[12:00:05] [Render thread/INFO]: [CHAT] <Alex> bad.e4mc.link\n";
        assert_eq!(extract_e4mc_link(log), None);
    }
}
