// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only CurseForge / Flame API client using `murmur2` mod fingerprinting.
//!
//! Zero hardcoded API keys: reads `PRISMFORK_CURSEFORGE_API_KEY` or the user's
//! saved `curseforgeApiKey` setting.

use crate::meta::http_client;
use crate::murmur2::murmur2_hash_bytes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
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
        out.push(CurseForgeModHit {
            id,
            slug,
            name,
            summary,
            download_count,
        });
    }
    Ok(out)
}

pub async fn search_mods(
    api_key: &str,
    query: &str,
    class_id: Option<u32>,
    game_version: Option<&str>,
    limit: u32,
) -> Result<Vec<CurseForgeModHit>, CurseForgeError> {
    let client = http_client().map_err(|e| CurseForgeError::Http(e.to_string()))?;
    let page_size = limit.clamp(1, 50).to_string();
    let game_id = MINECRAFT_GAME_ID.to_string();
    let mut req = client
        .get(format!("{CURSEFORGE_API_BASE}/mods/search"))
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .query(&[
            ("gameId", game_id.as_str()),
            ("searchFilter", query),
            ("pageSize", page_size.as_str()),
        ]);

    if let Some(cid) = class_id {
        req = req.query(&[("classId", cid.to_string())]);
    }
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
    parse_search_response(&bytes)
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
}
