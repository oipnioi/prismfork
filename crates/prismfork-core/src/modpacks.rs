// SPDX-License-Identifier: GPL-3.0-only
//! Safe `.mrpack` (Modrinth modpack) and generic `.zip` instance archive importer.

use crate::archive_path::is_safe_relative_archive_path;
use crate::mc_runtime::{download_file_verified, LaunchProgress};
use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::Semaphore;

const MAX_CONCURRENT_PACK_DOWNLOADS: usize = 16;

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
    mut on_progress: F,
) -> Result<MrpackSummary, ModpackError>
where
    F: FnMut(LaunchProgress) + Send,
{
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
        let mut handles = Vec::with_capacity(total);

        for (urls, dest, sha1) in downloads {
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
}
