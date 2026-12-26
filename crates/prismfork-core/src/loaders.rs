// SPDX-License-Identifier: GPL-3.0-only
//! Fabric and Quilt loader metadata resolution and Maven coordinate helpers.

use crate::archive_path::is_safe_relative_archive_path;
use crate::meta::{http_client, FABRIC_LOADER_URL, QUILT_LOADER_URL};
use crate::server_jar::is_valid_mc_version_segment;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

const DEFAULT_FABRIC_MAVEN: &str = "https://maven.fabricmc.net/";
const DEFAULT_QUILT_MAVEN: &str = "https://maven.quiltmc.org/repository/release/";

#[derive(Debug, Error)]
pub enum LoaderError {
    #[error("Unsupported mod loader '{0}'. Supported loaders right now: vanilla, fabric, quilt.")]
    UnsupportedLoader(String),
    #[error("Invalid Minecraft or loader version segment")]
    InvalidVersion,
    #[error("Invalid Maven coordinate: {0}")]
    InvalidMavenCoord(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersionEntry {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderLibrary {
    pub name: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderProfile {
    pub id: String,
    pub main_class: String,
    #[serde(default)]
    pub libraries: Vec<LoaderLibrary>,
    pub arguments: Option<LoaderArguments>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoaderArguments {
    #[serde(default)]
    pub game: Vec<Value>,
    #[serde(default)]
    pub jvm: Vec<Value>,
}

/// Converts a Maven coordinate (`group:artifact:version[:classifier][@ext]`)
/// into a safe relative repository path.
pub fn maven_coord_to_path(coord: &str) -> Result<String, LoaderError> {
    let trimmed = coord.trim();
    let (coords_part, ext) = match trimmed.split_once('@') {
        Some((c, e)) if !e.is_empty() => (c, e),
        Some(_) => return Err(LoaderError::InvalidMavenCoord(trimmed.to_string())),
        None => (trimmed, "jar"),
    };
    let parts: Vec<&str> = coords_part.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(LoaderError::InvalidMavenCoord(trimmed.to_string()));
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file_name = if parts.len() == 4 && !parts[3].is_empty() {
        format!("{artifact}-{version}-{}.{ext}", parts[3])
    } else {
        format!("{artifact}-{version}.{ext}")
    };
    let rel = format!("{group}/{artifact}/{version}/{file_name}");
    if !is_safe_relative_archive_path(&rel) {
        return Err(LoaderError::InvalidMavenCoord(trimmed.to_string()));
    }
    Ok(rel)
}

/// Builds the full HTTPS download URL for a loader library entry.
pub fn loader_library_url(loader: &str, lib: &LoaderLibrary) -> Result<(String, String), LoaderError> {
    let rel = maven_coord_to_path(&lib.name)?;
    let default_base = match loader {
        "quilt" => DEFAULT_QUILT_MAVEN,
        _ => DEFAULT_FABRIC_MAVEN,
    };
    let base = lib.url.as_deref().unwrap_or(default_base).trim();
    let base_normalized = if base.ends_with('/') {
        base.to_string()
    } else {
        format!("{base}/")
    };
    if !base_normalized.starts_with("https://") {
        return Err(LoaderError::InvalidMavenCoord(format!(
            "Refusing non-HTTPS Maven URL: {base_normalized}"
        )));
    }
    Ok((format!("{base_normalized}{rel}"), rel))
}

pub fn parse_loader_versions_json(bytes: &[u8]) -> Result<Vec<LoaderVersionEntry>, LoaderError> {
    let arr: Vec<Value> =
        serde_json::from_slice(bytes).map_err(|e| LoaderError::Parse(e.to_string()))?;
    let mut out = Vec::new();
    for item in arr {
        let Some(loader_obj) = item.get("loader") else {
            continue;
        };
        let Some(version) = loader_obj.get("version").and_then(Value::as_str) else {
            continue;
        };
        let stable = loader_obj
            .get("stable")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        out.push(LoaderVersionEntry {
            version: version.to_string(),
            stable,
        });
    }
    Ok(out)
}

pub async fn fetch_loader_versions(
    loader: &str,
    mc_version: &str,
) -> Result<Vec<LoaderVersionEntry>, LoaderError> {
    let base = match loader.to_ascii_lowercase().as_str() {
        "fabric" => FABRIC_LOADER_URL,
        "quilt" => QUILT_LOADER_URL,
        other => return Err(LoaderError::UnsupportedLoader(other.to_string())),
    };
    if !is_valid_mc_version_segment(mc_version) {
        return Err(LoaderError::InvalidVersion);
    }
    let url = format!("{base}/{}", mc_version.trim());
    let client = http_client().map_err(|e| LoaderError::Http(e.to_string()))?;
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| LoaderError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| LoaderError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| LoaderError::Http(e.to_string()))?;
    parse_loader_versions_json(&bytes)
}

pub async fn fetch_loader_profile(
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Result<LoaderProfile, LoaderError> {
    let loader_norm = loader.to_ascii_lowercase();
    let base = match loader_norm.as_str() {
        "fabric" => FABRIC_LOADER_URL,
        "quilt" => QUILT_LOADER_URL,
        other => return Err(LoaderError::UnsupportedLoader(other.to_string())),
    };
    if !is_valid_mc_version_segment(mc_version) || !is_valid_mc_version_segment(loader_version) {
        return Err(LoaderError::InvalidVersion);
    }
    let url = format!(
        "{base}/{}/{}/profile/json",
        mc_version.trim(),
        loader_version.trim()
    );
    let client = http_client().map_err(|e| LoaderError::Http(e.to_string()))?;
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| LoaderError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| LoaderError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| LoaderError::Http(e.to_string()))?;
    serde_json::from_slice::<LoaderProfile>(&bytes).map_err(|e| LoaderError::Parse(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_maven_coords_and_rejects_traversal() {
        assert_eq!(
            maven_coord_to_path("net.fabricmc:fabric-loader:0.16.9").unwrap(),
            "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar"
        );
        assert_eq!(
            maven_coord_to_path("org.ow2.asm:asm:9.7:sources@jar").unwrap(),
            "org/ow2/asm/asm/9.7/asm-9.7-sources.jar"
        );
        assert!(maven_coord_to_path("../evil:a:1.0").is_err());
        assert!(maven_coord_to_path("bad").is_err());
    }

    #[test]
    fn parses_fabric_loader_versions() {
        let raw = br#"[
            {"loader": {"version": "0.16.9", "stable": true}},
            {"loader": {"version": "0.17.0-beta.1", "stable": false}}
        ]"#;
        let list = parse_loader_versions_json(raw).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].version, "0.16.9");
        assert!(list[0].stable);
        assert!(!list[1].stable);
    }

    #[test]
    fn builds_https_library_url() {
        let lib = LoaderLibrary {
            name: "net.fabricmc:sponge-mixin:0.15.4+mixin.0.8.7".to_string(),
            url: None,
            sha1: None,
        };
        let (url, rel) = loader_library_url("fabric", &lib).unwrap();
        assert!(url.starts_with("https://maven.fabricmc.net/"));
        assert!(rel.ends_with("sponge-mixin-0.15.4+mixin.0.8.7.jar"));
    }
}
