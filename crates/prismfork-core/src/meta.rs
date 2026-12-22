// SPDX-License-Identifier: GPL-3.0-only
//! Async metadata fetching (Mojang version manifest, Fabric, Quilt) over HTTPS.

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sha2::Sha256;

pub const MOJANG_MANIFEST_URL: &str =
    "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
pub const FABRIC_LOADER_URL: &str = "https://meta.fabricmc.net/v2/versions/loader";
pub const QUILT_LOADER_URL: &str = "https://meta.quiltmc.org/v3/versions/loader";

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
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub release_time: String,
    pub sha1: Option<String>,
}

pub fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("PrismFork/", env!("CARGO_PKG_VERSION")))
        .build()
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

    Ok(manifest
        .versions
        .into_iter()
        .filter(|v| include_snapshots || v.version_type == "release")
        .collect())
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
}
