// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only CurseForge / Flame API client using `murmur2` mod fingerprinting.
//!
//! Zero hardcoded API keys: reads `PRISMFORK_CURSEFORGE_API_KEY` or the user's
//! saved `curseforgeApiKey` setting.

use crate::meta::http_client;
use crate::murmur2::murmur2_hash_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use thiserror::Error;

const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";
const MINECRAFT_GAME_ID: u32 = 432;

#[derive(Debug, Error)]
pub enum CurseForgeError {
    #[error("No CurseForge API key configured. Set PRISMFORK_CURSEFORGE_API_KEY or configure it in Settings → Services.")]
    MissingApiKey,
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeModHit {
    pub id: u64,
    pub slug: String,
    pub name: String,
    pub summary: String,
    pub download_count: u64,
    #[serde(default)]
    pub logo_url: Option<String>,
    #[serde(default)]
    pub homepage_url: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeCategory {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeFileEntry {
    pub id: u64,
    pub display_name: String,
    pub file_name: String,
    pub release_type: u8,
    pub download_url: Option<String>,
    pub sha1: Option<String>,
    pub game_versions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeFingerprintMatch {
    pub file_name: String,
    pub fingerprint: u32,
    pub mod_id: u64,
    pub display_name: String,
}

pub fn api_key_from_env() -> Option<String> {
    std::env::var("PRISMFORK_CURSEFORGE_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("PRISMFORK_CURSEFORGE_API_KEY")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
}

pub fn resolve_api_key(setting_override: Option<&str>) -> Option<String> {
    if let Some(env_key) = api_key_from_env() {
        return Some(env_key);
    }
    setting_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Computes CurseForge's whitespace-normalized Murmur2 fingerprint for a JAR.
pub fn curseforge_file_fingerprint(bytes: &[u8]) -> u32 {
    let filtered: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| !matches!(*b, 9 | 10 | 13 | 32))
        .collect();
    murmur2_hash_bytes(&filtered)
}

pub fn parse_search_response(bytes: &[u8]) -> Result<Vec<CurseForgeModHit>, CurseForgeError> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let Some(data) = doc.get("data").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(data.len());
    for item in data {
        let Some(id) = item.get("id").and_then(Value::as_u64) else {
            continue;
        };
        let name = item.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let slug = item.get("slug").and_then(Value::as_str).unwrap_or("").to_string();
        let summary = item.get("summary").and_then(Value::as_str).unwrap_or("").to_string();
        let download_count = item
            .get("downloadCount")
            .and_then(Value::as_f64)
            .map(|n| n.max(0.0) as u64)
            .unwrap_or(0);
        let logo_url = item
            .get("logo")
            .and_then(|l| l.get("thumbnailUrl").or_else(|| l.get("url")))
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://"))
            .map(ToString::to_string);
        let homepage_url = item
            .get("links")
            .and_then(|l| l.get("websiteUrl"))
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://"))
            .map(ToString::to_string);
        let author = item
            .get("authors")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|x| x.get("name"))
            .and_then(Value::as_str)
            .map(ToString::to_string);
        out.push(CurseForgeModHit {
            id,
            slug,
            name,
            summary,
            download_count,
            logo_url,
            homepage_url,
            author,
        });
    }
    Ok(out)
}

pub fn curseforge_loader_id(loader: &str) -> Option<u32> {
    match loader.trim().to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "liteloader" => Some(3),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

pub fn parse_categories_response(bytes: &[u8]) -> Result<Vec<CurseForgeCategory>, CurseForgeError> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let Some(data) = doc.get("data").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(data.len());
    for item in data {
        if item.get("isClass").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(id) = item
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
        else {
            continue;
        };
        let Some(name) = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if seen.insert(id) {
            out.push(CurseForgeCategory {
                id,
                name: name.to_string(),
            });
        }
    }
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(out)
}

pub async fn fetch_categories(
    api_key: &str,
    class_id: u32,
) -> Result<Vec<CurseForgeCategory>, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let game_id = MINECRAFT_GAME_ID.to_string();
    let class_str = class_id.to_string();
    let bytes = client
        .get(format!("{CURSEFORGE_API_BASE}/categories"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .query(&[("gameId", game_id.as_str()), ("classId", class_str.as_str())])
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    parse_categories_response(&bytes)
}

pub async fn fetch_mod_description(api_key: &str, mod_id: u64) -> Result<String, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let bytes = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/{mod_id}/description"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    Ok(doc
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string())
}

#[allow(clippy::too_many_arguments)]
fn build_search_query_pairs(
    query: &str,
    class_id: Option<u32>,
    game_version: Option<&str>,
    loaders: &[String],
    category_ids: &[u32],
    sort_field: u32,
    limit: u32,
    offset: u32,
) -> Vec<(String, String)> {
    // Matches PrismLauncher FlameAPI.h search parameters & FlameAPI.cpp sortField IDs (1..=8; 11 legacy newest).
    let effective_sort = if (1..=8).contains(&sort_field) || sort_field == 11 {
        sort_field
    } else {
        1
    };
    let mut pairs = vec![
        ("gameId".to_string(), MINECRAFT_GAME_ID.to_string()),
        ("index".to_string(), offset.to_string()),
        ("pageSize".to_string(), limit.clamp(1, 50).to_string()),
        ("sortField".to_string(), effective_sort.to_string()),
        ("sortOrder".to_string(), "desc".to_string()),
    ];
    if let Some(cid) = class_id {
        pairs.push(("classId".to_string(), cid.to_string()));
    }
    let trimmed_q = query.trim();
    if !trimmed_q.is_empty() {
        pairs.push(("searchFilter".to_string(), trimmed_q.to_string()));
    }
    if let Some(gv) = game_version.map(str::trim).filter(|s| !s.is_empty()) {
        pairs.push(("gameVersion".to_string(), gv.to_string()));
    }
    let mut loader_ids = Vec::new();
    for lid in loaders.iter().map(String::as_str).filter_map(curseforge_loader_id) {
        if !loader_ids.contains(&lid) {
            loader_ids.push(lid);
        }
    }
    if !loader_ids.is_empty() {
        let joined = loader_ids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        pairs.push(("modLoaderTypes".to_string(), format!("[{joined}]")));
    }
    let mut cat_ids = Vec::new();
    for &cid in category_ids {
        if cid > 0 && !cat_ids.contains(&cid) {
            cat_ids.push(cid);
        }
    }
    if !cat_ids.is_empty() {
        let joined = cat_ids
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        pairs.push(("categoryIds".to_string(), format!("[{joined}]")));
    }
    pairs
}

pub async fn search_mods(
    api_key: &str,
    query: &str,
    class_id: Option<u32>,
    game_version: Option<&str>,
    limit: u32,
) -> Result<Vec<CurseForgeModHit>, CurseForgeError> {
    search_mods_advanced(api_key, query, class_id, game_version, &[], &[], 1, limit, 0).await
}

pub async fn search_mods_filtered(
    api_key: &str,
    query: &str,
    class_id: Option<u32>,
    game_version: Option<&str>,
    loader: Option<&str>,
    sort_by: Option<&str>,
    limit: u32,
) -> Result<Vec<CurseForgeModHit>, CurseForgeError> {
    let loaders: Vec<String> = loader
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    let sort_field = match sort_by.unwrap_or("featured") {
        "downloads" => 6,
        "updated" => 3,
        "follows" | "popularity" => 2,
        "name" => 4,
        "author" => 5,
        "category" => 7,
        "game_version" => 8,
        "newest" => 11,
        _ => 1,
    };
    search_mods_advanced(
        api_key,
        query,
        class_id,
        game_version,
        &loaders,
        &[],
        sort_field,
        limit,
        0,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn search_mods_advanced(
    api_key: &str,
    query: &str,
    class_id: Option<u32>,
    game_version: Option<&str>,
    loaders: &[String],
    category_ids: &[u32],
    sort_field: u32,
    limit: u32,
    offset: u32,
) -> Result<Vec<CurseForgeModHit>, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let pairs = build_search_query_pairs(
        query,
        class_id,
        game_version,
        loaders,
        category_ids,
        sort_field,
        limit,
        offset,
    );
    let bytes = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/search"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .query(&pairs)
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    parse_search_response(&bytes)
}

fn parse_file_entry(item: &Value) -> Option<CurseForgeFileEntry> {
    let id = item.get("id").and_then(Value::as_u64)?;
    let file_name = item.get("fileName").and_then(Value::as_str).unwrap_or("").to_string();
    if file_name.is_empty() {
        return None;
    }
    let display_name = item
        .get("displayName")
        .and_then(Value::as_str)
        .unwrap_or(&file_name)
        .to_string();
    let release_type = item.get("releaseType").and_then(Value::as_u64).unwrap_or(1) as u8;
    let download_url = item
        .get("downloadUrl")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://"))
        .map(ToString::to_string);
    let sha1 = item
        .get("hashes")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find_map(|h| {
                if h.get("algo").and_then(Value::as_u64) == Some(1) {
                    h.get("value").and_then(Value::as_str).map(ToString::to_string)
                } else {
                    None
                }
            })
        });
    let game_versions = item
        .get("gameVersions")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(CurseForgeFileEntry {
        id,
        display_name,
        file_name,
        release_type,
        download_url,
        sha1,
        game_versions,
    })
}

pub async fn fetch_file_info(
    api_key: &str,
    mod_id: u64,
    file_id: u64,
) -> Result<CurseForgeFileEntry, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let bytes = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/{mod_id}/files/{file_id}"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let data = doc
        .get("data")
        .ok_or_else(|| CurseForgeError::Parse("Missing file data".to_string()))?;
    parse_file_entry(data)
        .ok_or_else(|| CurseForgeError::Parse("Invalid file metadata".to_string()))
}

pub async fn list_mod_files(
    api_key: &str,
    mod_id: u64,
    game_version: Option<&str>,
) -> Result<Vec<CurseForgeFileEntry>, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let mut req = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/{mod_id}/files"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .query(&[("pageSize", "25")]);
    if let Some(gv) = game_version.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.query(&[("gameVersion", gv)]);
    }
    let bytes = req
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let Some(data) = doc.get("data").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(data.len());
    for item in data {
        if let Some(entry) = parse_file_entry(item) {
            out.push(entry);
        }
    }
    Ok(out)
}

pub async fn install_mod_file_into_instance(
    api_key: &str,
    mod_id: u64,
    file_id: u64,
    instance_dir: &Path,
    category: &str,
) -> Result<String, CurseForgeError> {
    if !matches!(category, "mods" | "resourcepacks" | "shaderpacks" | "datapacks") {
        return Err(CurseForgeError::Parse(format!("Unsupported category: {category}")));
    }
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let bytes = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/{mod_id}/files/{file_id}"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let data = doc.get("data").ok_or_else(|| CurseForgeError::Parse("Missing file data".to_string()))?;
    let file_name = data
        .get("fileName")
        .and_then(Value::as_str)
        .ok_or_else(|| CurseForgeError::Parse("Missing fileName".to_string()))?;
    if !crate::instance_ops::is_safe_single_segment_name(file_name) {
        return Err(CurseForgeError::Parse(format!("Unsafe fileName: {file_name}")));
    }
    let url = data
        .get("downloadUrl")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://"))
        .ok_or_else(|| CurseForgeError::Parse("Author disabled third-party downloads for this file on CurseForge.".to_string()))?;
    let sha1 = data.get("hashes").and_then(Value::as_array).and_then(|arr| {
        arr.iter().find_map(|h| {
            if h.get("algo").and_then(Value::as_u64) == Some(1) {
                h.get("value").and_then(Value::as_str)
            } else {
                None
            }
        })
    });
    let target_dir = instance_dir.join(category);
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let dest = target_dir.join(file_name);
    crate::mc_runtime::download_file_verified(&client, url, &dest, sha1)
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;
    crate::instance_ops::record_mod_origin(
        instance_dir,
        file_name,
        "CurseForge",
        Some(&mod_id.to_string()),
        None,
    );
    Ok(file_name.to_string())
}

/// Computes fingerprints for `.jar` files in `mods_dir` and queries CurseForge.
pub async fn identify_mods_in_dir(
    api_key: &str,
    mods_dir: &Path,
) -> Result<Vec<CurseForgeFingerprintMatch>, CurseForgeError> {
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut fp_to_file: HashMap<u32, String> = HashMap::new();
    let mut fps: Vec<u32> = Vec::new();
    let entries = std::fs::read_dir(mods_dir).map_err(|e| CurseForgeError::Http(e.to_string()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".jar") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let fp = curseforge_file_fingerprint(&bytes);
        if fp_to_file.insert(fp, name).is_none() {
            fps.push(fp);
        }
    }
    if fps.is_empty() {
        return Ok(Vec::new());
    }

    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let payload = json!({ "fingerprints": fps });
    let bytes = client
        .post(format!("{CURSEFORGE_API_BASE}/fingerprints/{MINECRAFT_GAME_ID}"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| CurseForgeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| CurseForgeError::Http(e.to_string()))?;

    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| CurseForgeError::Parse(e.to_string()))?;
    let mut out = Vec::new();
    if let Some(exact) = doc
        .get("data")
        .and_then(|d| d.get("exactMatches"))
        .and_then(Value::as_array)
    {
        for m in exact {
            let Some(file) = m.get("file") else {
                continue;
            };
            let Some(fp) = file.get("fileFingerprint").and_then(Value::as_u64).map(|n| n as u32) else {
                continue;
            };
            let Some(file_name) = fp_to_file.get(&fp).cloned() else {
                continue;
            };
            let mod_id = m.get("id").and_then(Value::as_u64).unwrap_or(0);
            let display_name = file
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(&file_name)
                .to_string();
            out.push(CurseForgeFingerprintMatch {
                file_name,
                fingerprint: fp,
                mod_id,
                display_name,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_strips_curseforge_whitespace() {
        assert_eq!(
            curseforge_file_fingerprint(b"ab \t\r\ncd"),
            curseforge_file_fingerprint(b"abcd")
        );
        assert_eq!(curseforge_file_fingerprint(b"a b\ncd"), 0xc93f7a16);
    }

    #[test]
    fn parses_curseforge_search_json() {
        let raw = br#"{
            "data": [
                { "id": 123, "slug": "jei", "name": "JEI", "summary": "Recipe viewer", "downloadCount": 12345.0 }
            ]
        }"#;
        let hits = parse_search_response(raw).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, 123);
        assert_eq!(hits[0].download_count, 12345);
    }

    #[test]
    fn parses_curseforge_categories_json_and_skips_root_class() {
        let raw = br#"{
            "data": [
                { "id": 6, "name": "Mods", "isClass": true },
                { "id": 420, "name": "Storage", "isClass": false },
                { "id": 421, "name": "API and Library", "isClass": false },
                { "id": 420, "name": "Storage Duplicate", "isClass": false }
            ]
        }"#;
        let cats = parse_categories_response(raw).unwrap();
        assert_eq!(cats.len(), 2);
        assert_eq!(cats[0].id, 421);
        assert_eq!(cats[0].name, "API and Library");
        assert_eq!(cats[1].id, 420);
        assert_eq!(cats[1].name, "Storage");
    }

    #[test]
    fn builds_flame_search_query_arrays_and_sort_field() {
        let loaders = vec!["fabric".to_string(), "quilt".to_string(), "ornithe".to_string(), "fabric".to_string()];
        let pairs = build_search_query_pairs(" ", Some(6), Some("1.21.4"), &loaders, &[421, 420, 421, 0], 6, 30, 30);
        let map: HashMap<_, _> = pairs.into_iter().collect();
        assert_eq!(map.get("gameId").map(String::as_str), Some("432"));
        assert_eq!(map.get("classId").map(String::as_str), Some("6"));
        assert_eq!(map.get("index").map(String::as_str), Some("30"));
        assert_eq!(map.get("pageSize").map(String::as_str), Some("30"));
        assert_eq!(map.get("sortField").map(String::as_str), Some("6"));
        assert_eq!(map.get("sortOrder").map(String::as_str), Some("desc"));
        assert!(!map.contains_key("searchFilter"));
        assert_eq!(map.get("gameVersion").map(String::as_str), Some("1.21.4"));
        assert_eq!(map.get("modLoaderTypes").map(String::as_str), Some("[4,5]"));
        assert_eq!(map.get("categoryIds").map(String::as_str), Some("[421,420]"));
    }
}
