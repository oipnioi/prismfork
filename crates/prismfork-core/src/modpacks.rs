// SPDX-License-Identifier: GPL-3.0-only
//! Safe `.mrpack` (Modrinth modpack) and generic `.zip` instance archive importer.

use crate::archive_path::is_safe_relative_archive_path;
use crate::mc_runtime::{download_file_verified, LaunchProgress};
use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::Semaphore;

const MAX_CONCURRENT_PACK_DOWNLOADS: usize = 16;
const MAX_CONCURRENT_CF_DOWNLOADS: usize = 12;

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

#[derive(Debug, Error)]
pub enum ModpackError {
    #[error("Archive error: {0}")]
    Archive(String),
    #[error("IO error: {0}")]
    Io(String),
    #[error("Invalid modpack metadata: {0}")]
    InvalidIndex(String),
    #[error("Download error: {0}")]
    Download(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackSummary {
    pub name: String,
    pub game_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub file_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MrpackIndex {
    name: String,
    #[serde(default)]
    files: Vec<MrpackFile>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
struct MrpackFile {
    path: String,
    #[serde(default)]
    hashes: MrpackHashes,
    #[serde(default)]
    env: Option<MrpackEnv>,
    #[serde(default)]
    downloads: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct MrpackHashes {
    sha1: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct MrpackEnv {
    client: Option<String>,
}

fn resolve_loader_from_deps(deps: &BTreeMap<String, String>) -> (String, Option<String>) {
    if let Some(v) = deps.get("fabric-loader") {
        return ("fabric".to_string(), Some(v.clone()));
    }
    if let Some(v) = deps.get("quilt-loader") {
        return ("quilt".to_string(), Some(v.clone()));
    }
    if let Some(v) = deps.get("neoforge") {
        return ("neoforge".to_string(), Some(v.clone()));
    }
    if let Some(v) = deps.get("forge") {
        return ("forge".to_string(), Some(v.clone()));
    }
    ("vanilla".to_string(), None)
}

fn read_mrpack_index<R: Read + std::io::Seek>(reader: R) -> Result<MrpackIndex, ModpackError> {
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| ModpackError::Archive(e.to_string()))?;
    let mut index_file = archive
        .by_name("modrinth.index.json")
        .map_err(|_| ModpackError::InvalidIndex("Missing modrinth.index.json".to_string()))?;
    let mut buf = Vec::new();
    index_file
        .read_to_end(&mut buf)
        .map_err(|e| ModpackError::Io(e.to_string()))?;
    serde_json::from_slice::<MrpackIndex>(&buf)
        .map_err(|e| ModpackError::InvalidIndex(e.to_string()))
}

pub fn inspect_mrpack(mrpack_path: &Path) -> Result<MrpackSummary, ModpackError> {
    let file = std::fs::File::open(mrpack_path).map_err(|e| ModpackError::Io(e.to_string()))?;
    let index = read_mrpack_index(file)?;
    let game_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| ModpackError::InvalidIndex("Missing dependencies.minecraft".to_string()))?;
    let (loader, loader_version) = resolve_loader_from_deps(&index.dependencies);
    let file_count = index
        .files
        .iter()
        .filter(|f| {
            f.env
                .as_ref()
                .and_then(|e| e.client.as_deref())
                .is_none_or(|c| c != "unsupported")
        })
        .count();

    Ok(MrpackSummary {
        name: index.name,
        game_version,
        loader,
        loader_version,
        file_count,
    })
}

fn join_safe(root: &Path, rel: &str) -> Result<PathBuf, ModpackError> {
    if !is_safe_relative_archive_path(rel) {
        return Err(ModpackError::Archive(format!("Unsafe archive path: {rel}")));
    }
    let mut out = root.to_path_buf();
    for comp in rel.split('/') {
        out.push(comp);
    }
    Ok(out)
}

fn extract_overrides_reader<R: Read + std::io::Seek>(
    reader: R,
    instance_dir: &Path,
) -> Result<usize, ModpackError> {
    std::fs::create_dir_all(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let canon_root =
        std::fs::canonicalize(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| ModpackError::Archive(e.to_string()))?;
    let mut extracted = 0usize;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| ModpackError::Archive(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().replace('\\', "/");
        let rel = if let Some(rest) = raw_name.strip_prefix("overrides/") {
            rest
        } else if let Some(rest) = raw_name.strip_prefix("client-overrides/") {
            rest
        } else {
            continue;
        };
        if !is_safe_relative_archive_path(rel) {
            continue;
        }
        let target = join_safe(&canon_root, rel)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            let canon_parent =
                std::fs::canonicalize(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            if !canon_parent.starts_with(&canon_root) {
                continue;
            }
        }
        let mut out_file =
            std::fs::File::create(&target).map_err(|e| ModpackError::Io(e.to_string()))?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| ModpackError::Io(e.to_string()))?;
        extracted += 1;
    }

    Ok(extracted)
}

/// Downloads all client files in a `.mrpack` and safely extracts `overrides/` + `client-overrides/`.
pub async fn install_mrpack_into_instance<F>(
    mrpack_path: &Path,
    instance_dir: &Path,
    on_progress: F,
) -> Result<MrpackSummary, ModpackError>
where
    F: FnMut(LaunchProgress) + Send,
{
    install_mrpack_into_instance_cancellable(mrpack_path, instance_dir, None, on_progress).await
}

/// Cancellable variant of [`install_mrpack_into_instance`].
pub async fn install_mrpack_into_instance_cancellable<F>(
    mrpack_path: &Path,
    instance_dir: &Path,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<MrpackSummary, ModpackError>
where
    F: FnMut(LaunchProgress) + Send,
{
    if is_cancelled(cancel) {
        return Err(ModpackError::Download("Aborted by user.".to_string()));
    }
    let summary = inspect_mrpack(mrpack_path)?;
    let file = std::fs::File::open(mrpack_path).map_err(|e| ModpackError::Io(e.to_string()))?;
    let index = read_mrpack_index(file)?;

    let mut downloads: Vec<(Vec<String>, PathBuf, Option<String>)> = Vec::new();
    for entry in index.files {
        let is_client = entry
            .env
            .as_ref()
            .and_then(|e| e.client.as_deref())
            .is_none_or(|c| c != "unsupported");
        if !is_client {
            continue;
        }
        let norm_path = entry.path.replace('\\', "/");
        let dest = join_safe(instance_dir, &norm_path)?;
        let urls: Vec<String> = entry
            .downloads
            .into_iter()
            .filter(|u| u.starts_with("https://"))
            .collect();
        if urls.is_empty() {
            continue;
        }
        downloads.push((urls, dest, entry.hashes.sha1));
    }

    let total = downloads.len();
    on_progress(LaunchProgress {
        stage: "modpack".to_string(),
        message: format!("Downloading modpack files ({total})..."),
        current: 0,
        total,
    });

    if total > 0 {
        let client = http_client().map_err(|e| ModpackError::Download(e.to_string()))?;
        let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_PACK_DOWNLOADS));
        let done = Arc::new(AtomicUsize::new(0));
        type MrpackDownloadHandle = tokio::task::JoinHandle<Result<(usize, Option<String>), String>>;
        let mut handles: Vec<MrpackDownloadHandle> = Vec::with_capacity(total);

        for (urls, dest, sha1) in downloads {
            if is_cancelled(cancel) {
                for h in handles {
                    h.abort();
                }
                return Err(ModpackError::Download("Aborted by user.".to_string()));
            }
            let permit = sem
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| ModpackError::Download(e.to_string()))?;
            let client = client.clone();
            let done_c = done.clone();
            let is_modrinth = urls.iter().any(|u| u.starts_with("https://cdn.modrinth.com/"));
            let rel_mod_name = if dest.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("mods") {
                dest.file_name().and_then(|n| n.to_str()).map(ToString::to_string)
            } else {
                None
            };
            handles.push(tokio::spawn(async move {
                let mut last_err = String::from("No HTTPS mirror URLs available.");
                let mut ok = false;
                'outer: for attempt in 0..2 {
                    for url in &urls {
                        match download_file_verified(&client, url, &dest, sha1.as_deref()).await {
                            Ok(()) => {
                                ok = true;
                                break 'outer;
                            }
                            Err(e) => {
                                last_err = e.to_string();
                            }
                        }
                    }
                    if attempt == 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                    }
                }
                let count = done_c.fetch_add(1, Ordering::Relaxed) + 1;
                drop(permit);
                if ok {
                    Ok((count, if is_modrinth { rel_mod_name } else { None }))
                } else {
                    Err(last_err)
                }
            }));
        }

        let mut last_reported = 0usize;
        let mut modrinth_mods: Vec<String> = Vec::new();
        for h in handles {
            if is_cancelled(cancel) {
                return Err(ModpackError::Download("Aborted by user.".to_string()));
            }
            let (count, origin_name) = h
                .await
                .map_err(|e| ModpackError::Download(e.to_string()))?
                .map_err(ModpackError::Download)?;
            if let Some(fname) = origin_name {
                modrinth_mods.push(fname);
            }
            if count == total || count.saturating_sub(last_reported) >= 5 {
                last_reported = count;
                on_progress(LaunchProgress {
                    stage: "modpack".to_string(),
                    message: format!("Downloaded {count}/{total} modpack files..."),
                    current: count,
                    total,
                });
            }
        }
        if !modrinth_mods.is_empty() {
            let mut origins = crate::instance_ops::load_mod_origins(instance_dir);
            for fname in modrinth_mods {
                origins.insert(
                    fname,
                    crate::instance_ops::ModOriginMeta {
                        provider: "Modrinth".to_string(),
                        project_id: None,
                        homepage: None,
                    },
                );
            }
            if let Ok(json) = serde_json::to_vec_pretty(&origins) {
                let _ = std::fs::write(instance_dir.join(".pf_origins.json"), json);
            }
        }
    }

    if is_cancelled(cancel) {
        return Err(ModpackError::Download("Aborted by user.".to_string()));
    }
    on_progress(LaunchProgress {
        stage: "overrides".to_string(),
        message: "Extracting modpack overrides...".to_string(),
        current: 0,
        total: 1,
    });

    let mrpack_clone = mrpack_path.to_path_buf();
    let dir_clone = instance_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let f = std::fs::File::open(&mrpack_clone).map_err(|e| ModpackError::Io(e.to_string()))?;
        extract_overrides_reader(f, &dir_clone)
    })
    .await
    .map_err(|e| ModpackError::Io(e.to_string()))??;

    Ok(summary)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfPackSummary {
    pub name: String,
    pub version: String,
    pub game_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfPackInstallResult {
    pub summary: CfPackSummary,
    pub downloaded: usize,
    pub blocked_files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfManifest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    minecraft: CfMinecraftMeta,
    #[serde(default)]
    files: Vec<CfManifestFile>,
    #[serde(default)]
    overrides: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMinecraftMeta {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<CfModLoader>,
}

#[derive(Debug, Clone, Deserialize)]
struct CfModLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct CfManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "default_true")]
    required: bool,
}

fn default_true() -> bool {
    true
}

fn parse_cf_loader(mod_loaders: &[CfModLoader]) -> (String, Option<String>) {
    let chosen = mod_loaders
        .iter()
        .find(|m| m.primary)
        .or_else(|| mod_loaders.first());
    let Some(entry) = chosen else {
        return ("vanilla".to_string(), None);
    };
    let raw = entry.id.trim();
    if let Some((prefix, ver)) = raw.split_once('-') {
        let loader = match prefix.to_ascii_lowercase().as_str() {
            "fabric" => "fabric",
            "quilt" => "quilt",
            "neoforge" => "neoforge",
            "forge" => "forge",
            _ => "vanilla",
        };
        let version = (!ver.trim().is_empty()).then(|| ver.trim().to_string());
        (loader.to_string(), version)
    } else {
        ("vanilla".to_string(), None)
    }
}

fn read_cf_manifest<R: Read + std::io::Seek>(reader: R) -> Result<CfManifest, ModpackError> {
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| ModpackError::Archive(e.to_string()))?;
    let mut manifest_file = archive
        .by_name("manifest.json")
        .map_err(|_| ModpackError::InvalidIndex("Missing manifest.json".to_string()))?;
    let mut buf = Vec::new();
    manifest_file
        .read_to_end(&mut buf)
        .map_err(|e| ModpackError::Io(e.to_string()))?;
    serde_json::from_slice::<CfManifest>(&buf)
        .map_err(|e| ModpackError::InvalidIndex(e.to_string()))
}

fn extract_cf_overrides_reader<R: Read + std::io::Seek>(
    reader: R,
    instance_dir: &Path,
    overrides_dir_name: &str,
) -> Result<usize, ModpackError> {
    let norm_prefix = overrides_dir_name.trim_matches('/').replace('\\', "/");
    if norm_prefix.is_empty() || !is_safe_relative_archive_path(&norm_prefix) {
        return Ok(0);
    }
    let prefix = format!("{norm_prefix}/");
    std::fs::create_dir_all(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let canon_root =
        std::fs::canonicalize(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| ModpackError::Archive(e.to_string()))?;
    let mut extracted = 0usize;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| ModpackError::Archive(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().replace('\\', "/");
        let Some(rel) = raw_name.strip_prefix(&prefix) else {
            continue;
        };
        if !is_safe_relative_archive_path(rel) {
            continue;
        }
        let target = join_safe(&canon_root, rel)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            let canon_parent =
                std::fs::canonicalize(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            if !canon_parent.starts_with(&canon_root) {
                continue;
            }
        }
        let mut out_file =
            std::fs::File::create(&target).map_err(|e| ModpackError::Io(e.to_string()))?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| ModpackError::Io(e.to_string()))?;
        extracted += 1;
    }

    Ok(extracted)
}

pub fn inspect_cf_modpack_zip(zip_path: &Path) -> Result<CfPackSummary, ModpackError> {
    let file = std::fs::File::open(zip_path).map_err(|e| ModpackError::Io(e.to_string()))?;
    let manifest = read_cf_manifest(file)?;
    let (loader, loader_version) = parse_cf_loader(&manifest.minecraft.mod_loaders);
    Ok(CfPackSummary {
        name: manifest.name,
        version: manifest.version,
        game_version: manifest.minecraft.version,
        loader,
        loader_version,
        file_count: manifest.files.len(),
    })
}

pub async fn install_cf_modpack_into_instance<F>(
    api_key: &str,
    zip_path: &Path,
    instance_dir: &Path,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<CfPackInstallResult, ModpackError>
where
    F: FnMut(LaunchProgress) + Send,
{
    if is_cancelled(cancel) {
        return Err(ModpackError::Download("Aborted by user.".to_string()));
    }
    let summary = inspect_cf_modpack_zip(zip_path)?;
    let file = std::fs::File::open(zip_path).map_err(|e| ModpackError::Io(e.to_string()))?;
    let manifest = read_cf_manifest(file)?;
    let overrides_dir = manifest
        .overrides
        .clone()
        .unwrap_or_else(|| "overrides".to_string());

    let mods_dir = instance_dir.join("mods");
    tokio::fs::create_dir_all(&mods_dir)
        .await
        .map_err(|e| ModpackError::Io(e.to_string()))?;

    let files_to_install: Vec<CfManifestFile> = manifest
        .files
        .into_iter()
        .filter(|f| f.required)
        .collect();
    let total = files_to_install.len();
    on_progress(LaunchProgress {
        stage: "modpack".to_string(),
        message: format!("Resolving CurseForge modpack files ({total})..."),
        current: 0,
        total,
    });

    let mut downloaded = 0usize;
    let mut blocked_files = Vec::new();
    let mut cf_origins: Vec<(String, String)> = Vec::new();

    if total > 0 {
        let client = http_client().map_err(|e| ModpackError::Download(e.to_string()))?;
        let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_CF_DOWNLOADS));
        let done = Arc::new(AtomicUsize::new(0));
        let mut handles: Vec<tokio::task::JoinHandle<(usize, Result<CfFileOutcome, String>)>> =
            Vec::with_capacity(total);

        for mf in files_to_install {
            if is_cancelled(cancel) {
                for h in handles {
                    h.abort();
                }
                return Err(ModpackError::Download("Aborted by user.".to_string()));
            }
            let permit = sem
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| ModpackError::Download(e.to_string()))?;
            let api_key_s = api_key.to_string();
            let client = client.clone();
            let mods_dir_c = mods_dir.clone();
            let done_c = done.clone();
            handles.push(tokio::spawn(async move {
                let res = async {
                    let info = crate::curseforge::fetch_file_info(&api_key_s, mf.project_id, mf.file_id)
                        .await
                        .map_err(|e| e.to_string())?;
                    if !crate::instance_ops::is_safe_single_segment_name(&info.file_name) {
                        return Err(format!("Unsafe fileName for project {}: {}", mf.project_id, info.file_name));
                    }
                    let Some(url) = info.download_url.as_deref().filter(|u| u.starts_with("https://")) else {
                        return Ok(CfFileOutcome::Blocked(format!(
                            "{} (projectID={}, fileID={}) — third-party download disabled",
                            info.file_name, mf.project_id, mf.file_id
                        )));
                    };
                    let dest = mods_dir_c.join(&info.file_name);
                    download_file_verified(&client, url, &dest, info.sha1.as_deref())
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok(CfFileOutcome::Downloaded(info.file_name, mf.project_id.to_string()))
                }
                .await;
                let count = done_c.fetch_add(1, Ordering::Relaxed) + 1;
                drop(permit);
                (count, res)
            }));
        }

        let mut last_reported = 0usize;
        for h in handles {
            if is_cancelled(cancel) {
                return Err(ModpackError::Download("Aborted by user.".to_string()));
            }
            let (count, outcome) = h
                .await
                .map_err(|e| ModpackError::Download(e.to_string()))?;
            match outcome.map_err(ModpackError::Download)? {
                CfFileOutcome::Downloaded(fname, pid) => {
                    downloaded += 1;
                    cf_origins.push((fname, pid));
                }
                CfFileOutcome::Blocked(desc) => {
                    blocked_files.push(desc);
                }
            }
            if count == total || count.saturating_sub(last_reported) >= 5 {
                last_reported = count;
                on_progress(LaunchProgress {
                    stage: "modpack".to_string(),
                    message: format!("Processed {count}/{total} CurseForge files..."),
                    current: count,
                    total,
                });
            }
        }

        if !cf_origins.is_empty() {
            let mut origins = crate::instance_ops::load_mod_origins(instance_dir);
            for (fname, pid) in cf_origins {
                origins.insert(
                    fname,
                    crate::instance_ops::ModOriginMeta {
                        provider: "CurseForge".to_string(),
                        project_id: Some(pid),
                        homepage: None,
                    },
                );
            }
            if let Ok(json) = serde_json::to_vec_pretty(&origins) {
                let _ = std::fs::write(instance_dir.join(".pf_origins.json"), json);
            }
        }
    }

    if is_cancelled(cancel) {
        return Err(ModpackError::Download("Aborted by user.".to_string()));
    }
    on_progress(LaunchProgress {
        stage: "overrides".to_string(),
        message: "Extracting modpack overrides...".to_string(),
        current: 0,
        total: 1,
    });

    let zip_clone = zip_path.to_path_buf();
    let dir_clone = instance_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let f = std::fs::File::open(&zip_clone).map_err(|e| ModpackError::Io(e.to_string()))?;
        extract_cf_overrides_reader(f, &dir_clone, &overrides_dir)
    })
    .await
    .map_err(|e| ModpackError::Io(e.to_string()))??;

    Ok(CfPackInstallResult {
        summary,
        downloaded,
        blocked_files,
    })
}

enum CfFileOutcome {
    Downloaded(String, String),
    Blocked(String),
}

/// Safely extracts a generic exported instance `.zip` into `instance_dir`.
pub fn import_generic_zip(zip_path: &Path, instance_dir: &Path) -> Result<usize, ModpackError> {
    std::fs::create_dir_all(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let canon_root =
        std::fs::canonicalize(instance_dir).map_err(|e| ModpackError::Io(e.to_string()))?;
    let file = std::fs::File::open(zip_path).map_err(|e| ModpackError::Io(e.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| ModpackError::Archive(e.to_string()))?;
    let mut count = 0usize;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| ModpackError::Archive(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let rel = entry.name().replace('\\', "/");
        if rel.starts_with("natives/")
            || rel.ends_with(".prismfork_instance")
            || rel.ends_with(".prismfork_bisect.json")
            || !is_safe_relative_archive_path(&rel)
        {
            continue;
        }
        let target = join_safe(&canon_root, &rel)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            let canon_parent =
                std::fs::canonicalize(parent).map_err(|e| ModpackError::Io(e.to_string()))?;
            if !canon_parent.starts_with(&canon_root) {
                continue;
            }
        }
        let mut out_file =
            std::fs::File::create(&target).map_err(|e| ModpackError::Io(e.to_string()))?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| ModpackError::Io(e.to_string()))?;
        count += 1;
    }

    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_mrpack_and_extracts_safe_overrides_only() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            let index_json = r#"{
                "name": "Test Pack",
                "dependencies": { "minecraft": "1.21.4", "fabric-loader": "0.16.9" },
                "files": [
                    { "path": "mods/a.jar", "env": { "client": "required" }, "downloads": ["https://cdn.modrinth.com/a.jar"] },
                    { "path": "mods/server.jar", "env": { "client": "unsupported" }, "downloads": ["https://cdn.modrinth.com/s.jar"] }
                ]
            }"#;
            zw.start_file("modrinth.index.json", opts).unwrap();
            zw.write_all(index_json.as_bytes()).unwrap();
            zw.start_file("overrides/config/pack.toml", opts).unwrap();
            zw.write_all(b"ok = true").unwrap();
            zw.start_file("overrides/../escape.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        buf.set_position(0);
        let idx = read_mrpack_index(buf.clone()).unwrap();
        let (loader, lv) = resolve_loader_from_deps(&idx.dependencies);
        assert_eq!(loader, "fabric");
        assert_eq!(lv.as_deref(), Some("0.16.9"));

        let dir = std::env::temp_dir().join(format!("prismfork_mrp_{}", uuid::Uuid::new_v4()));
        buf.set_position(0);
        let extracted = extract_overrides_reader(buf, &dir).unwrap();
        assert_eq!(extracted, 1);
        assert!(dir.join("config/pack.toml").is_file());
        assert!(!dir.parent().unwrap().join("escape.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_cf_manifest_loaders() {
        let (l, v) = parse_cf_loader(&[
            CfModLoader { id: "forge-47.2.0".to_string(), primary: false },
            CfModLoader { id: "neoforge-21.1.0".to_string(), primary: true },
        ]);
        assert_eq!(l, "neoforge");
        assert_eq!(v.as_deref(), Some("21.1.0"));

        let (l2, v2) = parse_cf_loader(&[CfModLoader { id: "fabric-0.16.9".to_string(), primary: true }]);
        assert_eq!(l2, "fabric");
        assert_eq!(v2.as_deref(), Some("0.16.9"));

        let (l3, v3) = parse_cf_loader(&[]);
        assert_eq!(l3, "vanilla");
        assert!(v3.is_none());
    }

    #[test]
    fn inspects_cf_modpack_zip_and_extracts_safe_overrides_only() {
        let dir = std::env::temp_dir().join(format!("prismfork_cfp_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("pack.zip");
        {
            let f = std::fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            let manifest_json = r#"{
                "name": "CF Test Pack",
                "version": "1.2.3",
                "minecraft": {
                    "version": "1.20.1",
                    "modLoaders": [{ "id": "forge-47.3.0", "primary": true }]
                },
                "overrides": "overrides",
                "files": [
                    { "projectID": 100, "fileID": 200, "required": true },
                    { "projectID": 101, "fileID": 201, "required": false }
                ]
            }"#;
            zw.start_file("manifest.json", opts).unwrap();
            zw.write_all(manifest_json.as_bytes()).unwrap();
            zw.start_file("overrides/config/cf.toml", opts).unwrap();
            zw.write_all(b"cf = true").unwrap();
            zw.start_file("overrides/../cf_escape.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }

        let summary = inspect_cf_modpack_zip(&zip_path).unwrap();
        assert_eq!(summary.name, "CF Test Pack");
        assert_eq!(summary.version, "1.2.3");
        assert_eq!(summary.game_version, "1.20.1");
        assert_eq!(summary.loader, "forge");
        assert_eq!(summary.loader_version.as_deref(), Some("47.3.0"));
        assert_eq!(summary.file_count, 2);

        let inst_dir = dir.join("instance");
        let f = std::fs::File::open(&zip_path).unwrap();
        let extracted = extract_cf_overrides_reader(f, &inst_dir, "overrides").unwrap();
        assert_eq!(extracted, 1);
        assert!(inst_dir.join("config/cf.toml").is_file());
        assert!(!dir.join("cf_escape.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
