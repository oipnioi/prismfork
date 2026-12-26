// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only metadata resolvers and verified downloaders for Vanilla, PaperMC v2,
//! and Fabric dedicated server jars.

use crate::mc_runtime::download_file_verified;
use crate::meta::{fetch_mojang_versions, http_client};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

const PAPER_PROJECT_URL: &str = "https://api.papermc.io/v2/projects/paper";
const FABRIC_META_BASE: &str = "https://meta.fabricmc.net/v2/versions";

#[derive(Debug, Error)]
pub enum ServerJarError {
    #[error("Invalid Minecraft version string")]
    InvalidVersion,
    #[error("Unsupported server type: {0}")]
    UnsupportedType(String),
    #[error("Version or build not found: {0}")]
    NotFound(String),
    #[error("Checksum verification failed for {0}")]
    ChecksumMismatch(String),
    #[error("IO error: {0}")]
    Io(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Download error: {0}")]
    Download(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperProjectResponse {
    pub project_id: String,
    pub versions: Vec<String>,
}

/// Validates a Minecraft version segment before interpolating it into a URL path.
pub fn is_valid_mc_version_segment(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 || trimmed.contains("..") {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

pub async fn fetch_paper_versions() -> Result<Vec<String>, reqwest::Error> {
    let client = http_client()?;
    let resp: PaperProjectResponse = client
        .get(PAPER_PROJECT_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(resp.versions)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperBuildsResponse {
    pub builds: Vec<u32>,
}

pub async fn fetch_paper_latest_build(mc_version: &str) -> Result<Option<u32>, ServerJarError> {
    let clean = mc_version.trim();
    if !is_valid_mc_version_segment(clean) {
        return Err(ServerJarError::InvalidVersion);
    }
    let client = http_client().map_err(|e| ServerJarError::Http(e.to_string()))?;
    let url = format!("{PAPER_PROJECT_URL}/versions/{clean}");
    let resp: PaperBuildsResponse = client
        .get(url)
        .send()
        .await
        .map_err(|e| ServerJarError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ServerJarError::Http(e.to_string()))?
        .json()
        .await
        .map_err(|e| ServerJarError::Http(e.to_string()))?;
    Ok(resp.builds.into_iter().max())
}

async fn download_sha256_verified(url: &str, dest: &Path, expected_sha256: &str) -> Result<(), ServerJarError> {
    if !url.starts_with("https://") {
        return Err(ServerJarError::Download("Refusing non-HTTPS URL".to_string()));
    }
    let client = http_client().map_err(|e| ServerJarError::Http(e.to_string()))?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| ServerJarError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ServerJarError::Http(e.to_string()))?;

    let tmp = dest.with_extension("pf_tmp");
    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| ServerJarError::Io(e.to_string()))?;
    let mut hasher = Sha256::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| ServerJarError::Http(e.to_string()))?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| ServerJarError::Io(e.to_string()))?;
    }
    file.flush().await.map_err(|e| ServerJarError::Io(e.to_string()))?;
    drop(file);

    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_sha256.trim()) {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ServerJarError::ChecksumMismatch(dest.to_string_lossy().to_string()));
    }
    tokio::fs::rename(&tmp, dest)
        .await
        .map_err(|e| ServerJarError::Io(e.to_string()))?;
    Ok(())
}

/// Downloads a verified dedicated `server.jar` for `vanilla`, `paper`, or `fabric`.
pub async fn download_server_jar(
    server_type: &str,
    mc_version: &str,
    dest_jar: &Path,
) -> Result<(), ServerJarError> {
    let clean = mc_version.trim();
    if !is_valid_mc_version_segment(clean) {
        return Err(ServerJarError::InvalidVersion);
    }
    let client = http_client().map_err(|e| ServerJarError::Http(e.to_string()))?;

    match server_type.trim().to_ascii_lowercase().as_str() {
        "vanilla" => {
            let versions = fetch_mojang_versions(true)
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?;
            let summary = versions
                .into_iter()
                .find(|v| v.id == clean)
                .ok_or_else(|| ServerJarError::NotFound(clean.to_string()))?;
            let meta_bytes = client
                .get(&summary.url)
                .send()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .error_for_status()
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .bytes()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?;
            let doc: Value = serde_json::from_slice(&meta_bytes)
                .map_err(|e| ServerJarError::Download(e.to_string()))?;
            let srv = doc
                .get("downloads")
                .and_then(|d| d.get("server"))
                .ok_or_else(|| ServerJarError::NotFound(format!("server jar for {clean}")))?;
            let url = srv
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| ServerJarError::NotFound("server download url".to_string()))?;
            let sha1 = srv.get("sha1").and_then(Value::as_str);
            download_file_verified(&client, url, dest_jar, sha1)
                .await
                .map_err(|e| ServerJarError::Download(e.to_string()))
        }
        "paper" => {
            let build = fetch_paper_latest_build(clean)
                .await?
                .ok_or_else(|| ServerJarError::NotFound(format!("Paper build for {clean}")))?;
            let build_url = format!("{PAPER_PROJECT_URL}/versions/{clean}/builds/{build}");
            let meta_bytes = client
                .get(build_url)
                .send()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .error_for_status()
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .bytes()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?;
            let doc: Value = serde_json::from_slice(&meta_bytes)
                .map_err(|e| ServerJarError::Download(e.to_string()))?;
            let app = doc
                .get("downloads")
                .and_then(|d| d.get("application"))
                .ok_or_else(|| ServerJarError::NotFound("Paper application download".to_string()))?;
            let name = app
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| ServerJarError::NotFound("Paper jar filename".to_string()))?;
            let sha256 = app
                .get("sha256")
                .and_then(Value::as_str)
                .ok_or_else(|| ServerJarError::NotFound("Paper jar sha256".to_string()))?;
            let dl_url = format!(
                "{PAPER_PROJECT_URL}/versions/{clean}/builds/{build}/downloads/{name}"
            );
            download_sha256_verified(&dl_url, dest_jar, sha256).await
        }
        "fabric" => {
            let loader_list = crate::loaders::fetch_loader_versions("fabric", clean)
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?;
            let loader_ver = loader_list
                .iter()
                .find(|v| v.stable)
                .or_else(|| loader_list.first())
                .map(|v| v.version.clone())
                .ok_or_else(|| ServerJarError::NotFound(format!("Fabric loader for {clean}")))?;
            let inst_bytes = client
                .get(format!("{FABRIC_META_BASE}/installer"))
                .send()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .error_for_status()
                .map_err(|e| ServerJarError::Http(e.to_string()))?
                .bytes()
                .await
                .map_err(|e| ServerJarError::Http(e.to_string()))?;
            let installers: Vec<Value> = serde_json::from_slice(&inst_bytes)
                .map_err(|e| ServerJarError::Download(e.to_string()))?;
            let installer_ver = installers
                .iter()
                .find(|v| v.get("stable").and_then(Value::as_bool).unwrap_or(false))
                .or_else(|| installers.first())
                .and_then(|v| v.get("version").and_then(Value::as_str))
                .ok_or_else(|| ServerJarError::NotFound("Fabric installer".to_string()))?;
            let dl_url = format!(
                "{FABRIC_META_BASE}/loader/{clean}/{loader_ver}/{installer_ver}/server/jar"
            );
            download_file_verified(&client, &dl_url, dest_jar, None)
                .await
                .map_err(|e| ServerJarError::Download(e.to_string()))
        }
        other => Err(ServerJarError::UnsupportedType(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mc_version_segment() {
        assert!(is_valid_mc_version_segment("1.21.4"));
        assert!(is_valid_mc_version_segment("1.21.5-rc1"));
        assert!(!is_valid_mc_version_segment(""));
        assert!(!is_valid_mc_version_segment("../admin"));
        assert!(!is_valid_mc_version_segment("1.21?foo=bar"));
        assert!(!is_valid_mc_version_segment("1.21/builds"));
    }
}
