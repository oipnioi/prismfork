// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only Modrinth v2 search, version lookup, and verified install client
//! (zero telemetry, zero ads).

use crate::instance_ops::is_safe_single_segment_name;
use crate::mc_runtime::download_file_verified;
use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use thiserror::Error;

const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Error)]
pub enum ModrinthError {
    #[error("Invalid Modrinth project or version identifier")]
    InvalidId,
    #[error("Unsupported content category: {0}")]
    InvalidCategory(String),
    #[error("No downloadable file found for this version")]
    NoFile,
    #[error("Unsafe filename in Modrinth metadata: {0}")]
    UnsafeFilename(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Runtime download error: {0}")]
    Download(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthSearchResponse {
    pub hits: Vec<ModrinthProjectHit>,
    pub total_hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthProjectHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub project_type: String,
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthCategoryTag {
    pub name: String,
    pub project_type: String,
    #[serde(default)]
    pub header: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthSearchFilters {
    pub query: String,
    pub project_type: Option<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub client_side: bool,
    #[serde(default)]
    pub server_side: bool,
    #[serde(default)]
    pub open_source: bool,
    #[serde(default)]
    pub index: String,
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdateCandidate {
    pub file_name: String,
    pub current_sha1: String,
    pub version_id: String,
    pub version_number: String,
    pub project_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthProjectDetails {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub wiki_url: Option<String>,
    #[serde(default)]
    pub issues_url: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthFileHashes {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthFile {
    pub hashes: ModrinthFileHashes,
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthDependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<ModrinthFile>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDependency>,
}

pub fn is_safe_modrinth_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 64
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn pick_primary_file(version: &ModrinthVersion) -> Option<&ModrinthFile> {
    version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
}

pub async fn search_projects(
    query: &str,
    project_type: Option<&str>,
    limit: u32,
) -> Result<Vec<ModrinthProjectHit>, reqwest::Error> {
    search_projects_filtered(query, project_type, None, None, limit).await
}

pub async fn search_projects_filtered(
    query: &str,
    project_type: Option<&str>,
    loader: Option<&str>,
    game_version: Option<&str>,
    limit: u32,
) -> Result<Vec<ModrinthProjectHit>, reqwest::Error> {
    search_projects_sorted(query, project_type, loader, game_version, "relevance", limit).await
}

pub async fn search_projects_sorted(
    query: &str,
    project_type: Option<&str>,
    loader: Option<&str>,
    game_version: Option<&str>,
    index: &str,
    limit: u32,
) -> Result<Vec<ModrinthProjectHit>, reqwest::Error> {
    let loaders = loader
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("vanilla"))
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    let game_versions = game_version
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    search_projects_with_filters(&ModrinthSearchFilters {
        query: query.to_string(),
        project_type: project_type.map(ToString::to_string),
        loaders,
        game_versions,
        categories: Vec::new(),
        client_side: false,
        server_side: false,
        open_source: false,
        index: index.to_string(),
        limit,
        offset: 0,
    })
    .await
}

fn facet_or_group(prefix: &str, values: &[String]) -> Option<String> {
    let items: Vec<String> = values
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("vanilla"))
        .filter(|s| !s.contains('"') && !s.contains('\\'))
        .map(|s| format!("\"{prefix}:{s}\""))
        .collect();
    if items.is_empty() {
        None
    } else {
        Some(format!("[{}]", items.join(",")))
    }
}

pub async fn search_projects_with_filters(
    filters: &ModrinthSearchFilters,
) -> Result<Vec<ModrinthProjectHit>, reqwest::Error> {
    let client = http_client()?;
    let limit_str = filters.limit.clamp(1, 50).to_string();
    let offset_str = filters.offset.to_string();
    let safe_index = match filters.index.as_str() {
        "downloads" | "follows" | "newest" | "updated" => filters.index.as_str(),
        _ => "relevance",
    };
    let mut req = client
        .get(format!("{MODRINTH_API_BASE}/search"))
        .query(&[
            ("query", filters.query.as_str()),
            ("index", safe_index),
            ("limit", limit_str.as_str()),
            ("offset", offset_str.as_str()),
        ]);

    let mut groups: Vec<String> = Vec::new();
    if let Some(pt) = filters
        .project_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && let Some(g) = facet_or_group("project_type", &[pt.to_string()])
    {
        groups.push(g);
    }
    if let Some(g) = facet_or_group("categories", &filters.loaders) {
        groups.push(g);
    }
    if let Some(g) = facet_or_group("versions", &filters.game_versions) {
        groups.push(g);
    }
    for cat in &filters.categories {
        if let Some(g) = facet_or_group("categories", std::slice::from_ref(cat)) {
            groups.push(g);
        }
    }
    if filters.client_side {
        groups.push("[\"client_side:required\",\"client_side:optional\"]".to_string());
    }
    if filters.server_side {
        groups.push("[\"server_side:required\",\"server_side:optional\"]".to_string());
    }
    if filters.open_source {
        groups.push("[\"open_source:true\"]".to_string());
    }
    if !groups.is_empty() {
        let facets = format!("[{}]", groups.join(","));
        req = req.query(&[("facets", facets)]);
    }

    let resp: ModrinthSearchResponse = req.send().await?.error_for_status()?.json().await?;
    Ok(resp.hits)
}

pub async fn fetch_categories(project_type: &str) -> Result<Vec<ModrinthCategoryTag>, ModrinthError> {
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    let all: Vec<ModrinthCategoryTag> = client
        .get(format!("{MODRINTH_API_BASE}/tag/category"))
        .send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?;
    let pt = project_type.trim();
    let mut filtered: Vec<ModrinthCategoryTag> = all
        .into_iter()
        .filter(|c| pt.is_empty() || c.project_type == pt)
        .filter(|c| {
            !matches!(
                c.name.as_str(),
                "fabric" | "quilt" | "forge" | "neoforge" | "liteloader" | "babric" | "bta-babric" | "legacy-fabric" | "ornithe" | "rift"
            )
        })
        .collect();
    filtered.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(filtered)
}

pub async fn list_project_versions(
    project_id_or_slug: &str,
    loader: Option<&str>,
    game_version: Option<&str>,
) -> Result<Vec<ModrinthVersion>, ModrinthError> {
    let id = project_id_or_slug.trim();
    if !is_safe_modrinth_id(id) {
        return Err(ModrinthError::InvalidId);
    }
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    let mut req = client.get(format!("{MODRINTH_API_BASE}/project/{id}/version"));

    if let Some(ld) = loader
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("vanilla"))
    {
        req = req.query(&[("loaders", format!("[\"{ld}\"]"))]);
    }
    if let Some(gv) = game_version.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.query(&[("game_versions", format!("[\"{gv}\"]"))]);
    }

    req.send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json::<Vec<ModrinthVersion>>()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))
}

pub async fn fetch_project(
    project_id_or_slug: &str,
) -> Result<ModrinthProjectDetails, ModrinthError> {
    let id = project_id_or_slug.trim();
    if !is_safe_modrinth_id(id) {
        return Err(ModrinthError::InvalidId);
    }
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    client
        .get(format!("{MODRINTH_API_BASE}/project/{id}"))
        .send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json::<ModrinthProjectDetails>()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))
}

pub async fn lookup_version_by_file_sha1(
    file_path: &Path,
) -> Result<Option<ModrinthVersion>, ModrinthError> {
    use sha1::{Digest, Sha1};
    let bytes = std::fs::read(file_path).map_err(|e| ModrinthError::Download(e.to_string()))?;
    let mut h = Sha1::new();
    h.update(&bytes);
    let sha1 = hex::encode(h.finalize());
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    let resp = client
        .get(format!("{MODRINTH_API_BASE}/version_file/{sha1}"))
        .query(&[("algorithm", "sha1")])
        .send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let ver = resp
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json::<ModrinthVersion>()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?;
    Ok(Some(ver))
}

pub async fn fetch_version(version_id: &str) -> Result<ModrinthVersion, ModrinthError> {
    let id = version_id.trim();
    if !is_safe_modrinth_id(id) {
        return Err(ModrinthError::InvalidId);
    }
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    client
        .get(format!("{MODRINTH_API_BASE}/version/{id}"))
        .send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json::<ModrinthVersion>()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))
}

/// Downloads a Modrinth version into `<instance_dir>/<category>/`, optionally
/// installing required dependencies (depth-limited and cycle-safe).
pub async fn install_version_into_instance(
    instance_dir: &Path,
    category: &str,
    version_id: &str,
    loader: Option<&str>,
    game_version: Option<&str>,
    install_deps: bool,
) -> Result<Vec<String>, ModrinthError> {
    if !matches!(category, "mods" | "resourcepacks" | "shaderpacks" | "datapacks") {
        return Err(ModrinthError::InvalidCategory(category.to_string()));
    }
    let target_dir = instance_dir.join(category);
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| ModrinthError::Download(e.to_string()))?;
    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;

    let mut visited_projects = HashSet::<String>::new();
    let mut installed = Vec::<String>::new();
    let mut queue: Vec<(String, u8)> = vec![(version_id.to_string(), 0)];

    while let Some((cur_ver_id, depth)) = queue.pop() {
        let ver = fetch_version(&cur_ver_id).await?;
        if !visited_projects.insert(ver.project_id.clone()) {
            continue;
        }
        let file = pick_primary_file(&ver).ok_or(ModrinthError::NoFile)?;
        if !is_safe_single_segment_name(&file.filename) {
            return Err(ModrinthError::UnsafeFilename(file.filename.clone()));
        }
        let dest = target_dir.join(&file.filename);
        download_file_verified(&client, &file.url, &dest, file.hashes.sha1.as_deref())
            .await
            .map_err(|e| ModrinthError::Download(e.to_string()))?;
        let hp = format!("https://modrinth.com/project/{}", ver.project_id);
        crate::instance_ops::record_mod_origin(
            instance_dir,
            &file.filename,
            "Modrinth",
            Some(&ver.project_id),
            Some(&hp),
        );
        installed.push(file.filename.clone());

        if install_deps && category == "mods" && depth < 2 {
            for dep in &ver.dependencies {
                if dep.dependency_type != "required" {
                    continue;
                }
                if let Some(dep_ver_id) = dep.version_id.as_deref()
                    && is_safe_modrinth_id(dep_ver_id)
                {
                    queue.push((dep_ver_id.to_string(), depth + 1));
                } else if let Some(dep_proj_id) = dep.project_id.as_deref()
                    && !visited_projects.contains(dep_proj_id)
                    && let Ok(dep_vers) = list_project_versions(dep_proj_id, loader, game_version).await
                    && let Some(first) = dep_vers.first()
                {
                    queue.push((first.id.clone(), depth + 1));
                }
            }
        }
    }

    Ok(installed)
}

/// Checks all enabled `.jar` mods inside `mods_dir` against Modrinth's batch
/// SHA-1 update endpoint, returning only mods that have a newer version.
pub async fn check_mod_updates(
    instance_dir: &Path,
    loader: &str,
    game_version: &str,
) -> Result<Vec<ModUpdateCandidate>, ModrinthError> {
    use sha1::{Digest, Sha1};
    use std::collections::HashMap;

    let mods_dir = instance_dir.join("mods");
    if !mods_dir.is_dir() {
        return Ok(Vec::new());
    }
    let locks = crate::instance_ops::load_mod_locks(instance_dir);
    let mut hash_to_file: HashMap<String, String> = HashMap::new();
    let entries = std::fs::read_dir(&mods_dir).map_err(|e| ModrinthError::Download(e.to_string()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".jar") || locks.contains(&name) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let mut h = Sha1::new();
        h.update(&bytes);
        hash_to_file.insert(hex::encode(h.finalize()), name);
    }
    if hash_to_file.is_empty() {
        return Ok(Vec::new());
    }

    let loaders: Vec<&str> = if loader.is_empty() || loader.eq_ignore_ascii_case("vanilla") {
        Vec::new()
    } else {
        vec![loader]
    };
    let hashes: Vec<&String> = hash_to_file.keys().collect();
    let body = serde_json::json!({
        "hashes": hashes,
        "algorithm": "sha1",
        "loaders": loaders,
        "game_versions": [game_version],
    });

    let client = http_client().map_err(|e| ModrinthError::Http(e.to_string()))?;
    let resp: HashMap<String, ModrinthVersion> = client
        .post(format!("{MODRINTH_API_BASE}/version_files/update"))
        .json(&body)
        .send()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| ModrinthError::Http(e.to_string()))?
        .json()
        .await
        .map_err(|e| ModrinthError::Http(e.to_string()))?;

    let mut out = Vec::new();
    for (hash, ver) in resp {
        let Some(file_name) = hash_to_file.get(&hash) else {
            continue;
        };
        let same_hash = pick_primary_file(&ver)
            .and_then(|f| f.hashes.sha1.as_deref())
            .is_some_and(|s| s.eq_ignore_ascii_case(&hash));
        if same_hash {
            continue;
        }
        out.push(ModUpdateCandidate {
            file_name: file_name.clone(),
            current_sha1: hash,
            version_id: ver.id,
            version_number: ver.version_number,
            project_id: ver.project_id,
        });
    }
    out.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_modrinth_ids() {
        assert!(is_safe_modrinth_id("AANobbMI"));
        assert!(is_safe_modrinth_id("fabric-api"));
        assert!(!is_safe_modrinth_id(""));
        assert!(!is_safe_modrinth_id("../evil"));
        assert!(!is_safe_modrinth_id("a/b"));
    }

    #[test]
    fn picks_primary_file_or_first() {
        let ver = ModrinthVersion {
            id: "v1".to_string(),
            project_id: "p1".to_string(),
            name: "1.0".to_string(),
            version_number: "1.0".to_string(),
            version_type: "release".to_string(),
            game_versions: vec![],
            loaders: vec![],
            files: vec![
                ModrinthFile {
                    hashes: ModrinthFileHashes { sha1: None, sha512: None },
                    url: "https://cdn.modrinth.com/a.jar".to_string(),
                    filename: "a.jar".to_string(),
                    primary: false,
                    size: 10,
                },
                ModrinthFile {
                    hashes: ModrinthFileHashes { sha1: Some("abc".to_string()), sha512: None },
                    url: "https://cdn.modrinth.com/b.jar".to_string(),
                    filename: "b.jar".to_string(),
                    primary: true,
                    size: 20,
                },
            ],
            dependencies: vec![],
        };
        assert_eq!(pick_primary_file(&ver).unwrap().filename, "b.jar");
    }
}
