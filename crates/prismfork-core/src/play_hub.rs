// SPDX-License-Identifier: GPL-3.0-only
//! Async Play Hub scanner for Minecraft Java singleplayer worlds (`saves/`).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredWorld {
    pub folder_name: String,
    pub path: String,
    pub last_modified_secs: Option<i64>,
}

/// Scans an instance's `saves/` directory asynchronously for worlds containing `level.dat`.
pub async fn scan_worlds(saves_dir: &Path) -> Vec<DiscoveredWorld> {
    let mut entries = match tokio::fs::read_dir(saves_dir).await {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };

    let mut worlds = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let level_dat = path.join("level.dat");
        if tokio::fs::metadata(&level_dat).await.is_err() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let last_modified_secs = tokio::fs::metadata(&level_dat)
            .await
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);

        worlds.push(DiscoveredWorld {
            folder_name,
            path: path.to_string_lossy().to_string(),
            last_modified_secs,
        });
    }

    worlds.sort_by(|a, b| b.last_modified_secs.cmp(&a.last_modified_secs));
    worlds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn returns_empty_for_missing_saves_dir() {
        let missing = Path::new("definitely_nonexistent_prismfork_saves_dir");
        assert!(scan_worlds(missing).await.is_empty());
    }
}
