// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only search clients for ATLauncher, FTB, and Technic modpack catalogs.

use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ATL_PACKS_URL: &str = "https://api.atlauncher.com/v1/packs/simple";
const ATL_PACK_DETAIL_URL: &str = "https://api.atlauncher.com/v1/pack";
const FTB_SEARCH_URL: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack/search/20";
const FTB_PACK_DETAIL_URL: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack";
const TECHNIC_SEARCH_URL: &str = "https://api.technicpack.net/search";
const TECHNIC_PACK_DETAIL_URL: &str = "https://api.technicpack.net/modpack";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPackFile {
    pub path: String,
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPackVersion {
    pub id: String,
    pub name: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub download_url: Option<String>,
    pub files: Vec<ExternalPackFile>,
}

fn safe_https_url(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if !trimmed.starts_with("https://")
        || trimmed.len() > 2048
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F)
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn is_safe_pack_id(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty()
        && s.len() <= 128
        && s != "."
        && s != ".."
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPackHit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub url: Option<String>,
}

pub fn parse_atlauncher_packs(bytes: &[u8], query: &str) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(data) = doc.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let q = query.trim().to_ascii_lowercase();
    data.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let desc = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !q.is_empty()
                && !name.to_ascii_lowercase().contains(&q)
                && !desc.to_ascii_lowercase().contains(&q)
            {
                return None;
            }
            let id = item
                .get("id")
                .and_then(Value::as_u64)
                .map(|n| n.to_string())
                .unwrap_or_else(|| name.clone());
            Some(ExternalPackHit {
                id,
                name,
                description: desc,
                source: "atlauncher".to_string(),
                url: None,
            })
        })
        .take(30)
        .collect()
}

pub async fn search_atlauncher(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(ATL_PACKS_URL)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_atlauncher_packs(&bytes, query))
}

pub fn parse_ftb_search(bytes: &[u8]) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(packs) = doc.get("packs").and_then(Value::as_array) else {
        return Vec::new();
    };
    packs
        .iter()
        .filter_map(|id_val| id_val.as_u64())
        .take(20)
        .map(|id| ExternalPackHit {
            id: id.to_string(),
            name: format!("FTB Pack #{id}"),
            description: format!("Feed The Beast public pack ID {id}"),
            source: "ftb".to_string(),
            url: Some(format!("https://www.feed-the-beast.com/modpacks/{id}")),
        })
        .collect()
}

pub async fn search_ftb(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(FTB_SEARCH_URL)
        .query(&[("term", query.trim())])
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_ftb_search(&bytes))
}

pub fn parse_technic_search(bytes: &[u8]) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(packs) = doc.get("modpacks").and_then(Value::as_array) else {
        return Vec::new();
    };
    packs
        .iter()
        .filter_map(|item| {
            let slug = item.get("slug")?.as_str()?.to_string();
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&slug)
                .to_string();
            let url = item
                .get("url")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("https://"))
                .map(ToString::to_string);
            Some(ExternalPackHit {
                id: slug.clone(),
                name,
                description: format!("Technic slug: {slug}"),
                source: "technic".to_string(),
                url,
            })
        })
        .take(25)
        .collect()
}

pub async fn search_technic(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(TECHNIC_SEARCH_URL)
        .query(&[("q", query.trim()), ("build", "prismfork")])
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_technic_search(&bytes))
}

pub fn parse_atlauncher_versions(bytes: &[u8]) -> Vec<ExternalPackVersion> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(versions) = doc
        .get("data")
        .and_then(|d| d.get("versions"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    versions
        .iter()
        .filter_map(|item| {
            let ver = item.get("version")?.as_str()?.trim();
            if ver.is_empty() {
                return None;
            }
            let mc_version = item
                .get("minecraft")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let loader = item
                .get("loader")
                .and_then(|l| {
                    l.as_str()
                        .or_else(|| l.get("type").and_then(Value::as_str))
                })
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let download_url = safe_https_url(item.get("zip").and_then(Value::as_str))
                .or_else(|| safe_https_url(item.get("serverZip").and_then(Value::as_str)));
            Some(ExternalPackVersion {
                id: ver.to_string(),
                name: ver.to_string(),
                mc_version,
                loader,
                download_url,
                files: Vec::new(),
            })
        })
        .collect()
}

pub async fn list_atlauncher_versions(pack_id: &str) -> Result<Vec<ExternalPackVersion>, String> {
    let clean = pack_id.trim();
    if !is_safe_pack_id(clean) {
        return Err(format!("Invalid ATLauncher pack identifier: {pack_id}"));
    }
    let url = format!("{ATL_PACK_DETAIL_URL}/{clean}");
    let client = http_client().map_err(|e| e.to_string())?;
    let bytes = client
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_atlauncher_versions(&bytes))
}

pub fn parse_ftb_versions(bytes: &[u8]) -> Vec<ExternalPackVersion> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(versions) = doc.get("versions").and_then(Value::as_array) else {
        return Vec::new();
    };
    versions
        .iter()
        .filter_map(|item| {
            let id = item
                .get("id")
                .and_then(|v| {
                    v.as_u64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(str::to_string))
                })?;
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&id)
                .to_string();
            let mut mc_version = None;
            let mut loader = None;
            if let Some(targets) = item.get("targets").and_then(Value::as_array) {
                for t in targets {
                    let kind = t.get("type").and_then(Value::as_str).unwrap_or("");
                    let tname = t.get("name").and_then(Value::as_str).map(str::trim);
                    let tver = t.get("version").and_then(Value::as_str).map(str::trim);
                    if kind == "game" && tname == Some("minecraft") {
                        mc_version = tver.filter(|s| !s.is_empty()).map(ToString::to_string);
                    } else if kind == "modloader" {
                        loader = tname.filter(|s| !s.is_empty()).map(ToString::to_string);
                    }
                }
            }
            let files = item
                .get("files")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| {
                            let url = safe_https_url(f.get("url").and_then(Value::as_str))?;
                            let raw_path = f.get("path").and_then(Value::as_str)?.trim();
                            let norm = raw_path.trim_start_matches('/').replace('\\', "/");
                            if !crate::archive_path::is_safe_relative_archive_path(&norm) {
                                return None;
                            }
                            let sha1 = f
                                .get("sha1")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(ToString::to_string);
                            let size = f.get("size").and_then(Value::as_u64);
                            Some(ExternalPackFile {
                                path: norm,
                                url,
                                sha1,
                                size,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(ExternalPackVersion {
                id,
                name,
                mc_version,
                loader,
                download_url: None,
                files,
            })
        })
        .collect()
}

pub async fn list_ftb_versions(pack_id: &str) -> Result<Vec<ExternalPackVersion>, String> {
    let clean = pack_id.trim();
    if clean.is_empty() || !clean.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("Invalid FTB pack ID: {pack_id}"));
    }
    let url = format!("{FTB_PACK_DETAIL_URL}/{clean}");
    let client = http_client().map_err(|e| e.to_string())?;
    let bytes = client
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_ftb_versions(&bytes))
}

pub fn parse_technic_versions(bytes: &[u8]) -> Vec<ExternalPackVersion> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(ver) = doc
        .get("version")
        .or_else(|| doc.get("recommended"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Vec::new();
    };
    let name = doc
        .get("displayName")
        .or_else(|| doc.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(ver)
        .to_string();
    let mc_version = doc
        .get("minecraft")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let download_url = safe_https_url(doc.get("url").and_then(Value::as_str));
    vec![ExternalPackVersion {
        id: ver.to_string(),
        name,
        mc_version,
        loader: None,
        download_url,
        files: Vec::new(),
    }]
}

pub async fn list_technic_versions(slug: &str) -> Result<Vec<ExternalPackVersion>, String> {
    let clean = slug.trim();
    if !is_safe_pack_id(clean) {
        return Err(format!("Invalid Technic pack slug: {slug}"));
    }
    let url = format!("{TECHNIC_PACK_DETAIL_URL}/{clean}");
    let client = http_client().map_err(|e| e.to_string())?;
    let bytes = client
        .get(&url)
        .query(&[("build", "prismfork")])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_technic_versions(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_atlauncher_ftb_and_technic_catalogs() {
        let atl = br#"{"data":[{"id":1,"name":"SkyFactory","description":"Skyblock pack"},{"id":2,"name":"Other","description":"Tech"}]}"#;
        let atl_hits = parse_atlauncher_packs(atl, "sky");
        assert_eq!(atl_hits.len(), 1);
        assert_eq!(atl_hits[0].name, "SkyFactory");

        let ftb = br#"{"packs":[123,456]}"#;
        assert_eq!(parse_ftb_search(ftb).len(), 2);

        let tech = br#"{"modpacks":[{"slug":"tekkit","name":"Tekkit","url":"https://www.technicpack.net/modpack/tekkit"}]}"#;
        let tech_hits = parse_technic_search(tech);
        assert_eq!(tech_hits.len(), 1);
        assert_eq!(tech_hits[0].id, "tekkit");
    }

    #[test]
    fn parses_thirdparty_versions_and_enforces_https() {
        let atl = br#"{
            "data": {
                "versions": [
                    {
                        "version": "1.2.0",
                        "minecraft": "1.20.1",
                        "loader": { "type": "fabric" },
                        "zip": "http://insecure.example/pack.zip"
                    },
                    {
                        "version": "1.3.0",
                        "minecraft": "1.21.1",
                        "loader": "neoforge",
                        "serverZip": "https://cdn.example/server.zip"
                    }
                ]
            }
        }"#;
        let atl_vers = parse_atlauncher_versions(atl);
        assert_eq!(atl_vers.len(), 2);
        assert_eq!(atl_vers[0].mc_version.as_deref(), Some("1.20.1"));
        assert_eq!(atl_vers[0].loader.as_deref(), Some("fabric"));
        assert!(atl_vers[0].download_url.is_none());
        assert_eq!(
            atl_vers[1].download_url.as_deref(),
            Some("https://cdn.example/server.zip")
        );

        let ftb = br#"{
            "versions": [
                {
                    "id": 99,
                    "name": "2.0.0",
                    "targets": [
                        { "type": "game", "name": "minecraft", "version": "1.20.4" },
                        { "type": "modloader", "name": "fabric", "version": "0.15.7" }
                    ],
                    "files": [
                        { "path": "mods/example.jar", "url": "https://cdn.modpacks.ch/example.jar", "sha1": "abc", "size": 1024 },
                        { "path": "../evil.jar", "url": "https://cdn.modpacks.ch/evil.jar" },
                        { "path": "mods/http.jar", "url": "http://cdn.modpacks.ch/http.jar" }
                    ]
                }
            ]
        }"#;
        let ftb_vers = parse_ftb_versions(ftb);
        assert_eq!(ftb_vers.len(), 1);
        assert_eq!(ftb_vers[0].id, "99");
        assert_eq!(ftb_vers[0].mc_version.as_deref(), Some("1.20.4"));
        assert_eq!(ftb_vers[0].loader.as_deref(), Some("fabric"));
        assert_eq!(ftb_vers[0].files.len(), 1);
        assert_eq!(ftb_vers[0].files[0].path, "mods/example.jar");

        let tech = br#"{
            "name": "tekkit",
            "displayName": "Tekkit Classic",
            "version": "3.1.2",
            "minecraft": "1.2.5",
            "url": "https://cdn.technicpack.net/tekkit.zip"
        }"#;
        let tech_vers = parse_technic_versions(tech);
        assert_eq!(tech_vers.len(), 1);
        assert_eq!(tech_vers[0].id, "3.1.2");
        assert_eq!(tech_vers[0].mc_version.as_deref(), Some("1.2.5"));
        assert_eq!(
            tech_vers[0].download_url.as_deref(),
            Some("https://cdn.technicpack.net/tekkit.zip")
        );

        assert!(is_safe_pack_id("skyfactory-4"));
        assert!(!is_safe_pack_id("../escape"));
        assert!(!is_safe_pack_id("a/b"));
    }
}
