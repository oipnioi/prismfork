// SPDX-License-Identifier: GPL-3.0-only
//! Async metadata fetching (Mojang version manifest, Fabric, Quilt) over HTTPS.

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

pub const MOJANG_MANIFEST_URL: &str =
    "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
pub const FABRIC_LOADER_URL: &str = "https://meta.fabricmc.net/v2/versions/loader";
pub const QUILT_LOADER_URL: &str = "https://meta.quiltmc.org/v3/versions/loader";
const MANIFEST_CACHE_TTL_SECS: u64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MojangManifest {
    pub latest: MojangLatest,
    pub versions: Vec<MojangVersionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MojangLatest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MojangVersionSummary {
    pub id: String,
    #[serde(alias = "type")]
    pub version_type: String,
    pub url: String,
    pub release_time: String,
    pub sha1: Option<String>,
}

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(16)
        .user_agent(concat!("PrismFork/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let _ = HTTP_CLIENT.set(client.clone());
    Ok(client)
}

fn filter_manifest(
    manifest: MojangManifest,
    include_snapshots: bool,
) -> Vec<MojangVersionSummary> {
    manifest
        .versions
        .into_iter()
        .filter(|v| include_snapshots || v.version_type == "release")
        .collect()
}

pub async fn fetch_mojang_versions(
    include_snapshots: bool,
) -> Result<Vec<MojangVersionSummary>, reqwest::Error> {
    let client = http_client()?;
    let manifest: MojangManifest = client
        .get(MOJANG_MANIFEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(filter_manifest(manifest, include_snapshots))
}

/// Fetches the Mojang manifest with a Modrinth-style disk cache (1h TTL) and
/// stale-cache offline fallback so the Create/Download dialog opens instantaneously.
pub async fn fetch_mojang_versions_cached(
    meta_root: &Path,
    include_snapshots: bool,
    force_refresh: bool,
) -> Result<Vec<MojangVersionSummary>, String> {
    let cache_path = meta_root.join("version_manifest_v2.json");
    let cached_manifest: Option<(MojangManifest, bool)> = tokio::fs::read(&cache_path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<MojangManifest>(&bytes).ok())
        .map(|parsed| {
            let is_fresh = std::fs::metadata(&cache_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
                .is_some_and(|age| age.as_secs() < MANIFEST_CACHE_TTL_SECS);
            (parsed, is_fresh)
        });

    let stale_manifest = match cached_manifest {
        Some((manifest, true)) if !force_refresh => {
            return Ok(filter_manifest(manifest, include_snapshots));
        }
        Some((manifest, _)) => Some(manifest),
        None => None,
    };

    let fetched = async {
        let client = http_client().map_err(|e| e.to_string())?;
        let bytes = client
            .get(MOJANG_MANIFEST_URL)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .bytes()
            .await
            .map_err(|e| e.to_string())?;
        let manifest: MojangManifest =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let _ = tokio::fs::create_dir_all(meta_root).await;
        let tmp_path = cache_path.with_extension("json.tmp");
        if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp_path, &cache_path).await;
        }
        Ok::<MojangManifest, String>(manifest)
    }
    .await;

    match fetched {
        Ok(manifest) => Ok(filter_manifest(manifest, include_snapshots)),
        Err(err) => {
            if let Some(stale) = stale_manifest {
                Ok(filter_manifest(stale, include_snapshots))
            } else {
                Err(err)
            }
        }
    }
}

pub fn verify_sha1_hex(bytes: &[u8], expected_hex: &str) -> bool {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> bool {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_sha1_and_sha256() {
        assert!(verify_sha1_hex(
            b"prismfork",
            "d4250ba6f5a430011bc72a48d6f820cdd0ef91a0"
        ));
        assert!(!verify_sha1_hex(b"prismfork", "0000"));
        let mut h = Sha256::new();
        h.update(b"prismfork");
        let expected = hex::encode(h.finalize());
        assert!(verify_sha256_hex(b"prismfork", &expected));
        assert!(!verify_sha256_hex(b"prismfork", "0000"));
    }

    #[test]
    fn deserializes_mojang_type_and_serializes_version_type() {
        let raw = r#"{"id":"26.4.1","type":"release","url":"https://example.com/26.4.1.json","releaseTime":"2026-12-17T14:36:40+00:00","sha1":null}"#;
        let parsed: MojangVersionSummary = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.version_type, "release");
        let out = serde_json::to_value(&parsed).unwrap();
        assert_eq!(out.get("versionType").and_then(|v| v.as_str()), Some("release"));
    }
}
