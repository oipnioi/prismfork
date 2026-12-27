// SPDX-License-Identifier: GPL-3.0-only
//! Mod loader metadata resolution (Fabric, Quilt, NeoForge, Forge) and Maven coordinate helpers.
//!
//! Note on LiteLoader: legacy `dl.liteloader.com` Maven metadata is no longer reliably
//! available, so LiteLoader is gracefully rejected with an explicit unsupported error.
//!
//! Note on modern 1.13+ Forge/NeoForge installers: this module resolves `version.json`
//! directly from the official installer JAR so `mainClass`, `libraries`, and `arguments`
//! can be merged into launch preparation. Executing `install_profile.json` patch
//! processors (SRG/MCP remapping, client patching) is not yet performed automatically.

use crate::archive_path::is_safe_relative_archive_path;
use crate::meta::{http_client, FABRIC_LOADER_URL, QUILT_LOADER_URL};
use crate::server_jar::is_valid_mc_version_segment;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Cursor, Read};
use thiserror::Error;

const DEFAULT_FABRIC_MAVEN: &str = "https://maven.fabricmc.net/";
const DEFAULT_QUILT_MAVEN: &str = "https://maven.quiltmc.org/repository/release/";
const DEFAULT_NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/";
const DEFAULT_FORGE_MAVEN: &str = "https://maven.minecraftforge.net/";
const NEOFORGE_VERSIONS_URL: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const FORGE_PROMOTIONS_URL: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

#[derive(Debug, Error)]
pub enum LoaderError {
    #[error(
        "Unsupported mod loader '{0}'. Supported loaders right now: vanilla, fabric, quilt, neoforge, forge."
    )]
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
    let default_base = match loader.to_ascii_lowercase().as_str() {
        "quilt" => DEFAULT_QUILT_MAVEN,
        "neoforge" => DEFAULT_NEOFORGE_MAVEN,
        "forge" => DEFAULT_FORGE_MAVEN,
        _ => DEFAULT_FABRIC_MAVEN,
    };
    let raw_url = lib.url.as_deref().unwrap_or(default_base).trim();
    // If a Forge/NeoForge installer `version.json` provides a direct artifact URL
    // (ending in `.jar` etc.), enforce HTTPS and use it directly.
    if raw_url.ends_with(".jar") || raw_url.ends_with(".zip") {
        if !raw_url.starts_with("https://") {
            return Err(LoaderError::InvalidMavenCoord(format!(
                "Refusing non-HTTPS Maven URL: {raw_url}"
            )));
        }
        return Ok((raw_url.to_string(), rel));
    }
    let base_normalized = if raw_url.ends_with('/') {
        raw_url.to_string()
    } else {
        format!("{raw_url}/")
    };
    if !base_normalized.starts_with("https://") {
        return Err(LoaderError::InvalidMavenCoord(format!(
            "Refusing non-HTTPS Maven URL: {base_normalized}"
        )));
    }
    Ok((format!("{base_normalized}{rel}"), rel))
}

/// Builds the official HTTPS installer JAR URL for `forge` or `neoforge`.
pub fn loader_installer_url(
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Result<String, LoaderError> {
    if !is_valid_mc_version_segment(mc_version) || !is_valid_mc_version_segment(loader_version) {
        return Err(LoaderError::InvalidVersion);
    }
    let mc = mc_version.trim();
    let ver = loader_version.trim();
    match loader.to_ascii_lowercase().as_str() {
        "neoforge" => Ok(format!(
            "{DEFAULT_NEOFORGE_MAVEN}net/neoforged/neoforge/{ver}/neoforge-{ver}-installer.jar"
        )),
        "forge" => Ok(format!(
            "{DEFAULT_FORGE_MAVEN}net/minecraftforge/forge/{mc}-{ver}/forge-{mc}-{ver}-installer.jar"
        )),
        other => Err(LoaderError::UnsupportedLoader(other.to_string())),
    }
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

fn neoforge_version_prefix(mc_version: &str) -> Option<String> {
    let trimmed = mc_version.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("1.") {
        let mut parts = rest.split('.');
        let minor = parts.next()?.parse::<u32>().ok()?;
        let patch = match parts.next() {
            Some(p) => p.parse::<u32>().ok()?,
            None => 0,
        };
        if parts.next().is_some() {
            return None;
        }
        return Some(format!("{minor}.{patch}."));
    }
    // Non-1.x versions (e.g. 26.x CalVer) match strictly by version prefix instead of returning all.
    Some(format!("{trimmed}."))
}

/// Parses NeoForge Maven API JSON (`{"versions": [...]}`) and filters entries matching `mc_version`.
pub fn parse_neoforge_versions_json(
    bytes: &[u8],
    mc_version: &str,
) -> Result<Vec<LoaderVersionEntry>, LoaderError> {
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| LoaderError::Parse(e.to_string()))?;
    let versions = doc
        .get("versions")
        .and_then(Value::as_array)
        .ok_or_else(|| LoaderError::Parse("NeoForge versions payload missing 'versions'".to_string()))?;
    let prefix = neoforge_version_prefix(mc_version);
    let mut out: Vec<LoaderVersionEntry> = versions
        .iter()
        .filter_map(Value::as_str)
        .filter(|v| prefix.as_deref().is_none_or(|p| v.starts_with(p)))
        .map(|v| LoaderVersionEntry {
            version: v.to_string(),
            stable: !v.contains("-beta") && !v.contains("-alpha"),
        })
        .collect();
    out.reverse();
    Ok(out)
}

/// Parses Forge `promotions_slim.json` and extracts `recommended` / `latest` entries for `mc_version`.
pub fn parse_forge_promotions_json(
    bytes: &[u8],
    mc_version: &str,
) -> Result<Vec<LoaderVersionEntry>, LoaderError> {
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| LoaderError::Parse(e.to_string()))?;
    let promos = doc
        .get("promos")
        .and_then(Value::as_object)
        .ok_or_else(|| LoaderError::Parse("Forge promotions payload missing 'promos'".to_string()))?;
    let mc = mc_version.trim();
    let mut out = Vec::new();
    let recommended_key = format!("{mc}-recommended");
    if let Some(ver) = promos.get(&recommended_key).and_then(Value::as_str) {
        out.push(LoaderVersionEntry {
            version: ver.to_string(),
            stable: true,
        });
    }
    let latest_key = format!("{mc}-latest");
    if let Some(ver) = promos.get(&latest_key).and_then(Value::as_str)
        && !out.iter().any(|e| e.version == ver)
    {
        out.push(LoaderVersionEntry {
            version: ver.to_string(),
            stable: false,
        });
    }
    Ok(out)
}

/// Parses a Forge/NeoForge installer `version.json` into a normalized `LoaderProfile`.
pub fn parse_installer_version_profile_json(bytes: &[u8]) -> Result<LoaderProfile, LoaderError> {
    let doc: Value =
        serde_json::from_slice(bytes).map_err(|e| LoaderError::Parse(e.to_string()))?;
    let id = doc
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| LoaderError::Parse("Installer version.json missing 'id'".to_string()))?
        .to_string();
    let main_class = doc
        .get("mainClass")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            LoaderError::Parse("Installer version.json missing 'mainClass'".to_string())
        })?
        .to_string();
    let mut libraries = Vec::new();
    if let Some(arr) = doc.get("libraries").and_then(Value::as_array) {
        for item in arr {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            // Validate Maven coordinate against path traversal early.
            maven_coord_to_path(name)?;
            let artifact = item.get("downloads").and_then(|d| d.get("artifact"));
            let url = artifact
                .and_then(|a| a.get("url"))
                .and_then(Value::as_str)
                .filter(|u| !u.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    item.get("url")
                        .and_then(Value::as_str)
                        .filter(|u| !u.is_empty())
                        .map(ToOwned::to_owned)
                });
            let sha1 = artifact
                .and_then(|a| a.get("sha1"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    item.get("sha1")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                });
            libraries.push(LoaderLibrary {
                name: name.to_string(),
                url,
                sha1,
            });
        }
    }
    let arguments = doc
        .get("arguments")
        .cloned()
        .and_then(|v| serde_json::from_value::<LoaderArguments>(v).ok());
    Ok(LoaderProfile {
        id,
        main_class,
        libraries,
        arguments,
    })
}

/// Extracts and parses `version.json` from a Forge or NeoForge installer JAR.
pub fn extract_loader_profile_from_installer(
    installer_bytes: &[u8],
) -> Result<LoaderProfile, LoaderError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(installer_bytes))
        .map_err(|e| LoaderError::Parse(format!("Invalid installer JAR: {e}")))?;
    let mut entry = archive
        .by_name("version.json")
        .map_err(|_| LoaderError::Parse("Installer JAR is missing version.json".to_string()))?;
    let mut raw = Vec::new();
    entry
        .read_to_end(&mut raw)
        .map_err(|e| LoaderError::Parse(e.to_string()))?;
    parse_installer_version_profile_json(&raw)
}

pub async fn fetch_loader_versions(
    loader: &str,
    mc_version: &str,
) -> Result<Vec<LoaderVersionEntry>, LoaderError> {
    if !is_valid_mc_version_segment(mc_version) {
        return Err(LoaderError::InvalidVersion);
    }
    let loader_norm = loader.to_ascii_lowercase();
    let client = http_client().map_err(|e| LoaderError::Http(e.to_string()))?;
    match loader_norm.as_str() {
        "fabric" | "quilt" => {
            let base = if loader_norm == "fabric" {
                FABRIC_LOADER_URL
            } else {
                QUILT_LOADER_URL
            };
            let url = format!("{base}/{}", mc_version.trim());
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
        "neoforge" => {
            let bytes = client
                .get(NEOFORGE_VERSIONS_URL)
                .send()
                .await
                .map_err(|e| LoaderError::Http(e.to_string()))?
                .error_for_status()
                .map_err(|e| LoaderError::Http(e.to_string()))?
                .bytes()
                .await
                .map_err(|e| LoaderError::Http(e.to_string()))?;
            parse_neoforge_versions_json(&bytes, mc_version)
        }
        "forge" => {
            let bytes = client
                .get(FORGE_PROMOTIONS_URL)
                .send()
                .await
                .map_err(|e| LoaderError::Http(e.to_string()))?
                .error_for_status()
                .map_err(|e| LoaderError::Http(e.to_string()))?
                .bytes()
                .await
                .map_err(|e| LoaderError::Http(e.to_string()))?;
            parse_forge_promotions_json(&bytes, mc_version)
        }
        "liteloader" => Err(LoaderError::UnsupportedLoader(
            "liteloader (legacy Maven metadata is unavailable)".to_string(),
        )),
        other => Err(LoaderError::UnsupportedLoader(other.to_string())),
    }
}

pub async fn fetch_loader_profile(
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Result<LoaderProfile, LoaderError> {
    if !is_valid_mc_version_segment(mc_version) || !is_valid_mc_version_segment(loader_version) {
        return Err(LoaderError::InvalidVersion);
    }
    let loader_norm = loader.to_ascii_lowercase();
    let client = http_client().map_err(|e| LoaderError::Http(e.to_string()))?;
    match loader_norm.as_str() {
        "fabric" | "quilt" => {
            let base = if loader_norm == "fabric" {
                FABRIC_LOADER_URL
            } else {
                QUILT_LOADER_URL
            };
            let url = format!(
                "{base}/{}/{}/profile/json",
                mc_version.trim(),
                loader_version.trim()
            );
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
            serde_json::from_slice::<LoaderProfile>(&bytes)
                .map_err(|e| LoaderError::Parse(e.to_string()))
        }
        "neoforge" | "forge" => {
            let url = loader_installer_url(&loader_norm, mc_version, loader_version)?;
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
            extract_loader_profile_from_installer(&bytes)
        }
        "liteloader" => Err(LoaderError::UnsupportedLoader(
            "liteloader (legacy Maven metadata is unavailable)".to_string(),
        )),
        other => Err(LoaderError::UnsupportedLoader(other.to_string())),
    }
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
    fn parses_neoforge_versions_filtered_by_mc() {
        let raw = br#"{
            "isSnapshot": false,
            "versions": ["20.4.190", "21.1.70-beta", "21.1.72"]
        }"#;
        let list = parse_neoforge_versions_json(raw, "1.21.1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].version, "21.1.72");
        assert!(list[0].stable);
        assert_eq!(list[1].version, "21.1.70-beta");
        assert!(!list[1].stable);

        // 1.21 must match 21.0.x strictly, not 21.1.x; non-1.x must not leak 21.x.
        let raw_exact = br#"{
            "versions": ["20.4.190", "21.0.167", "21.1.72", "26.1.0"]
        }"#;
        let v121 = parse_neoforge_versions_json(raw_exact, "1.21").unwrap();
        assert_eq!(v121.len(), 1);
        assert_eq!(v121[0].version, "21.0.167");
        let v261 = parse_neoforge_versions_json(raw_exact, "26.1").unwrap();
        assert_eq!(v261.len(), 1);
        assert_eq!(v261[0].version, "26.1.0");
    }

    #[test]
    fn parses_forge_promotions_json() {
        let raw = br#"{
            "homepage": "https://files.minecraftforge.net/net/minecraftforge/forge/",
            "promos": {
                "1.20.1-recommended": "47.2.0",
                "1.20.1-latest": "47.3.0",
                "1.19.2-latest": "43.4.0"
            }
        }"#;
        let list = parse_forge_promotions_json(raw, "1.20.1").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].version, "47.2.0");
        assert!(list[0].stable);
        assert_eq!(list[1].version, "47.3.0");
        assert!(!list[1].stable);
    }

    #[test]
    fn parses_installer_version_profile_json() {
        let raw = br#"{
            "id": "neoforge-21.1.72",
            "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
            "libraries": [
                {
                    "name": "net.neoforged:neoforge:21.1.72",
                    "downloads": {
                        "artifact": {
                            "url": "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.72/neoforge-21.1.72.jar",
                            "sha1": "abc123"
                        }
                    }
                }
            ],
            "arguments": {
                "game": ["--fml.neoForgeVersion", "21.1.72"],
                "jvm": ["-DignoreList=bootstraplauncher"]
            }
        }"#;
        let profile = parse_installer_version_profile_json(raw).unwrap();
        assert_eq!(profile.id, "neoforge-21.1.72");
        assert_eq!(
            profile.main_class,
            "cpw.mods.bootstraplauncher.BootstrapLauncher"
        );
        assert_eq!(profile.libraries.len(), 1);
        assert_eq!(profile.libraries[0].sha1.as_deref(), Some("abc123"));
        assert!(profile.arguments.is_some());
    }

    #[test]
    fn builds_https_library_and_installer_urls() {
        let lib = LoaderLibrary {
            name: "net.fabricmc:sponge-mixin:0.15.4+mixin.0.8.7".to_string(),
            url: None,
            sha1: None,
        };
        let (url, rel) = loader_library_url("fabric", &lib).unwrap();
        assert!(url.starts_with("https://maven.fabricmc.net/"));
        assert!(rel.ends_with("sponge-mixin-0.15.4+mixin.0.8.7.jar"));

        let nf = loader_installer_url("neoforge", "1.21.1", "21.1.72").unwrap();
        assert_eq!(
            nf,
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.72/neoforge-21.1.72-installer.jar"
        );
        let fg = loader_installer_url("forge", "1.20.1", "47.3.0").unwrap();
        assert_eq!(
            fg,
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.3.0/forge-1.20.1-47.3.0-installer.jar"
        );
        assert!(loader_installer_url("forge", "../bad", "47.3.0").is_err());

        let insecure_lib = LoaderLibrary {
            name: "net.minecraftforge:forge:1.20.1-47.3.0".to_string(),
            url: Some("http://insecure.example/".to_string()),
            sha1: None,
        };
        assert!(loader_library_url("forge", &insecure_lib).is_err());
    }
}
