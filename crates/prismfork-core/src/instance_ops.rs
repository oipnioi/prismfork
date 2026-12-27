// SPDX-License-Identifier: GPL-3.0-only
//! Safe instance content management (mods, packs, worlds, screenshots),
//! file-backed Mod Bisect persistence, copy, zip export, folder open, and shortcuts.

use crate::db::{ensure_instance_dir, safe_instance_slug};
use crate::mod_bisect::{BisectOutcome, ModBisectState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const BISECT_STATE_FILE: &str = ".prismfork_bisect.json";
const ALLOWED_CATEGORIES: &[&str] = &[
    "mods",
    "resourcepacks",
    "shaderpacks",
    "datapacks",
    "screenshots",
    "saves",
];
const MAX_LOG_TAIL_BYTES: u64 = 128 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentItem {
    pub file_name: String,
    pub display_name: String,
    pub enabled: bool,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_secs: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub icon_data_url: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

const MOD_LOCKS_FILE: &str = ".pf_mod_locks.json";
const MOD_ORIGINS_FILE: &str = ".pf_origins.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModOriginMeta {
    pub provider: String,
    pub project_id: Option<String>,
    pub homepage: Option<String>,
}

pub fn load_mod_locks(instance_dir: &Path) -> BTreeSet<String> {
    let path = instance_dir.join(MOD_LOCKS_FILE);
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<BTreeSet<String>>(&b).ok())
        .unwrap_or_default()
}

pub fn set_mod_lock(instance_dir: &Path, file_name: &str, locked: bool) -> Result<bool, String> {
    if !is_safe_single_segment_name(file_name) {
        return Err(format!("Unsafe filename: {file_name}"));
    }
    let mut locks = load_mod_locks(instance_dir);
    let base = file_name.strip_suffix(".disabled").unwrap_or(file_name).to_string();
    if locked {
        locks.insert(base);
    } else {
        locks.remove(&base);
        locks.remove(file_name);
    }
    let path = instance_dir.join(MOD_LOCKS_FILE);
    let json = serde_json::to_vec_pretty(&locks).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to save mod locks: {e}"))?;
    Ok(locked)
}

pub fn load_mod_origins(instance_dir: &Path) -> std::collections::BTreeMap<String, ModOriginMeta> {
    let path = instance_dir.join(MOD_ORIGINS_FILE);
    std::fs::read(&path)
        .ok()
        .and_then(|b| {
            serde_json::from_slice::<std::collections::BTreeMap<String, ModOriginMeta>>(&b).ok()
        })
        .unwrap_or_default()
}

pub fn record_mod_origin(
    instance_dir: &Path,
    file_name: &str,
    provider: &str,
    project_id: Option<&str>,
    homepage: Option<&str>,
) {
    if !is_safe_single_segment_name(file_name) {
        return;
    }
    let mut map = load_mod_origins(instance_dir);
    let base = file_name.strip_suffix(".disabled").unwrap_or(file_name).to_string();
    let safe_hp = homepage
        .map(str::trim)
        .filter(|u| u.starts_with("https://"))
        .map(ToString::to_string);
    map.insert(
        base,
        ModOriginMeta {
            provider: provider.to_string(),
            project_id: project_id.map(ToString::to_string),
            homepage: safe_hp,
        },
    );
    let path = instance_dir.join(MOD_ORIGINS_FILE);
    if let Ok(json) = serde_json::to_vec_pretty(&map) {
        let _ = std::fs::write(&path, json);
    }
}

// Kept at 64 KiB so apps/desktop IPC JSON payloads stay bounded.
const MAX_MOD_ICON_BYTES: usize = 64 * 1024;
const MAX_MOD_JSON_BYTES: u64 = 128 * 1024;

#[derive(Default)]
struct JarModMeta {
    title: Option<String>,
    version: Option<String>,
    provider: Option<String>,
    icon_data_url: Option<String>,
    homepage: Option<String>,
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn image_mime_from_magic(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn read_zip_text<R: Read + Seek>(archive: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
    let entry = archive.by_name(name).ok()?;
    if entry.size() > MAX_MOD_JSON_BYTES {
        return None;
    }
    let mut text = String::new();
    entry.take(MAX_MOD_JSON_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

fn read_zip_icon_data_url<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    icon_path: &str,
) -> Option<String> {
    let norm = icon_path.trim().trim_start_matches('/').replace('\\', "/");
    if !crate::archive_path::is_safe_relative_archive_path(&norm) {
        return None;
    }
    let entry = archive.by_name(&norm).ok()?;
    if entry.size() == 0 || entry.size() > MAX_MOD_ICON_BYTES as u64 {
        return None;
    }
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.take(MAX_MOD_ICON_BYTES as u64).read_to_end(&mut buf).ok()?;
    let mime = image_mime_from_magic(&buf)?;
    Some(format!("data:{mime};base64,{}", base64_encode(&buf)))
}

fn extract_toml_string_field(toml_text: &str, key: &str) -> Option<String> {
    for line in toml_text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(key) else {
            continue;
        };
        let Some(val) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let v = val.trim();
        if let Some(inner) = v.strip_prefix('"').and_then(|s| s.split('"').next()) {
            let cleaned = inner.trim();
            if !cleaned.is_empty() && !cleaned.contains("${") {
                return Some(cleaned.to_string());
            }
        }
        if let Some(inner) = v.strip_prefix('\'').and_then(|s| s.split('\'').next()) {
            let cleaned = inner.trim();
            if !cleaned.is_empty() && !cleaned.contains("${") {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

fn pick_icon_from_json(icon_val: Option<&serde_json::Value>) -> Option<String> {
    let val = icon_val?;
    if let Some(s) = val.as_str() {
        return Some(s.to_string());
    }
    let obj = val.as_object()?;
    obj.iter()
        .filter_map(|(k, v)| Some((k.parse::<u32>().unwrap_or(0), v.as_str()?.to_string())))
        .max_by_key(|(sz, _)| *sz)
        .map(|(_, path)| path)
}

fn safe_https_url(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|u| u.starts_with("https://"))
        .map(ToString::to_string)
}

fn extract_jar_mod_meta(jar_path: &Path) -> JarModMeta {
    let Ok(file) = std::fs::File::open(jar_path) else {
        return JarModMeta::default();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return JarModMeta::default();
    };

    let mut icon_rel: Option<String> = None;
    let mut meta = JarModMeta::default();

    if let Some(text) = read_zip_text(&mut archive, "fabric.mod.json")
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
    {
        meta.title = val
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        meta.version = val
            .get("version")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains("${"))
            .map(ToString::to_string);
        icon_rel = pick_icon_from_json(val.get("icon"));
        meta.homepage = val.get("contact").and_then(|c| {
            safe_https_url(c.get("homepage").and_then(|v| v.as_str()))
                .or_else(|| safe_https_url(c.get("sources").and_then(|v| v.as_str())))
        });
        meta.provider = Some("Fabric".to_string());
    } else if let Some(text) = read_zip_text(&mut archive, "quilt.mod.json")
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&text)
    {
        let ql = val.get("quilt_loader");
        let md = ql.and_then(|q| q.get("metadata"));
        meta.title = md
            .and_then(|m| m.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        meta.version = ql
            .and_then(|q| q.get("version"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        icon_rel = pick_icon_from_json(md.and_then(|m| m.get("icon")));
        meta.homepage = md.and_then(|m| m.get("contact")).and_then(|c| {
            safe_https_url(c.get("homepage").and_then(|v| v.as_str()))
                .or_else(|| safe_https_url(c.get("sources").and_then(|v| v.as_str())))
        });
        meta.provider = Some("Quilt".to_string());
    } else if let Some(text) = read_zip_text(&mut archive, "META-INF/neoforge.mods.toml") {
        meta.title = extract_toml_string_field(&text, "displayName");
        meta.version = extract_toml_string_field(&text, "version");
        icon_rel = extract_toml_string_field(&text, "logoFile");
        meta.homepage = safe_https_url(extract_toml_string_field(&text, "displayURL").as_deref());
        meta.provider = Some("NeoForge".to_string());
    } else if let Some(text) = read_zip_text(&mut archive, "META-INF/mods.toml") {
        meta.title = extract_toml_string_field(&text, "displayName");
        meta.version = extract_toml_string_field(&text, "version");
        icon_rel = extract_toml_string_field(&text, "logoFile");
        meta.homepage = safe_https_url(extract_toml_string_field(&text, "displayURL").as_deref());
        meta.provider = Some("Forge".to_string());
    }

    if let Some(rel) = icon_rel {
        meta.icon_data_url = read_zip_icon_data_url(&mut archive, &rel);
    }
    meta
}

/// Strict single-segment filename validator (no slashes, `..`, NUL, or empty).
pub fn is_safe_single_segment_name(raw: &str) -> bool {
    let trimmed = raw.trim();
    !(trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains(':'))
}

fn validate_category(category: &str) -> Result<&'static str, String> {
    ALLOWED_CATEGORIES
        .iter()
        .copied()
        .find(|c| *c == category)
        .ok_or_else(|| format!("Unsupported content category: {category}"))
}

fn resolve_child_strict(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if !is_safe_single_segment_name(name) {
        return Err(format!("Unsafe filename: {name}"));
    }
    let canon_parent = std::fs::canonicalize(parent)
        .map_err(|e| format!("Failed to resolve directory: {e}"))?;
    let candidate = canon_parent.join(name);
    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|e| format!("Entry not found: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("Refusing to operate on symlink entry".to_string());
    }
    let canon_child = std::fs::canonicalize(&candidate)
        .map_err(|e| format!("Failed to resolve entry: {e}"))?;
    if canon_child.parent() != Some(canon_parent.as_path()) {
        return Err("Refusing path outside category directory".to_string());
    }
    Ok(canon_child)
}

pub fn copy_local_content_file(
    instance_dir: &Path,
    category: &str,
    src_path: &Path,
) -> Result<String, String> {
    let cat = validate_category(category)?;
    if !matches!(cat, "mods" | "resourcepacks" | "shaderpacks" | "datapacks") {
        return Err(format!("Adding files is not supported for {cat}"));
    }
    if !src_path.is_file() {
        return Err("Source file does not exist.".to_string());
    }
    let file_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid filename.".to_string())?
        .to_string();
    if !is_safe_single_segment_name(&file_name) {
        return Err(format!("Unsafe filename: {file_name}"));
    }
    let target_dir = instance_dir.join(cat);
    std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let dst = target_dir.join(&file_name);
    if dst.exists()
        && std::fs::canonicalize(src_path).ok() == std::fs::canonicalize(&dst).ok()
    {
        return Ok(file_name);
    }
    std::fs::copy(src_path, &dst).map_err(|e| format!("Failed to copy file: {e}"))?;
    Ok(file_name)
}

const ROLLBACK_DIR: &str = ".pf_rollback";

pub fn has_mods_rollback(instance_dir: &Path) -> bool {
    instance_dir.join(ROLLBACK_DIR).join("mods").is_dir()
}

/// Saves a snapshot of `mods/` before applying updates so users can roll back cleanly.
pub fn snapshot_mods_for_rollback(instance_dir: &Path) -> Result<(), String> {
    let mods_dir = instance_dir.join("mods");
    if !mods_dir.is_dir() {
        return Ok(());
    }
    let snap_dir = instance_dir.join(ROLLBACK_DIR).join("mods");
    if snap_dir.exists() {
        std::fs::remove_dir_all(&snap_dir).map_err(|e| e.to_string())?;
    }
    copy_dir_recursive(&mods_dir, &snap_dir)
}

/// Restores `mods/` from the last rollback snapshot.
pub fn restore_mods_rollback(instance_dir: &Path) -> Result<(), String> {
    let snap_dir = instance_dir.join(ROLLBACK_DIR).join("mods");
    if !snap_dir.is_dir() {
        return Err("No rollback snapshot available.".to_string());
    }
    let mods_dir = instance_dir.join("mods");
    if mods_dir.exists() {
        std::fs::remove_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    }
    copy_dir_recursive(&snap_dir, &mods_dir)
}

/// Opens a native OS file dialog without adding extra dependencies or shell interpolation.
pub fn pick_local_file_native(filter_ext: &str) -> Result<Option<String>, String> {
    let clean_ext = filter_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    #[cfg(windows)]
    {
        let filter = match clean_ext.as_str() {
            "mrpack" => "Modpack / Zip (*.mrpack;*.zip)|*.mrpack;*.zip|All files (*.*)|*.*",
            "jar" => "Mods / Packs (*.jar;*.zip)|*.jar;*.zip|All files (*.*)|*.*",
            "png" => "PNG Images (*.png)|*.png|All files (*.*)|*.*",
            "icon" => "Icons (*.svg;*.png;*.ico;*.gif;*.jpg;*.jpeg;*.webp)|*.svg;*.png;*.ico;*.gif;*.jpg;*.jpeg;*.webp|All files (*.*)|*.*",
            _ => "All files (*.*)|*.*",
        };
        let script = concat!(
            "Add-Type -AssemblyName System.Windows.Forms; ",
            "$d = New-Object System.Windows.Forms.OpenFileDialog; ",
            "$d.Filter = $env:PF_FILTER; ",
            "if ($d.ShowDialog() -eq 'OK') { [Console]::Out.Write($d.FileName) }"
        );
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", script])
            .env("PF_FILTER", filter);
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to open file dialog: {e}"))?;
        if !out.status.success() {
            return Err("File dialog failed.".to_string());
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if s.is_empty() { None } else { Some(s) })
    }
    #[cfg(target_os = "macos")]
    {
        let _ = clean_ext;
        let out = std::process::Command::new("osascript")
            .args(["-e", "POSIX path of (choose file)"])
            .output()
            .map_err(|e| format!("Failed to open file dialog: {e}"))?;
        if !out.status.success() {
            return Ok(None);
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if s.is_empty() { None } else { Some(s) })
    }
    #[cfg(target_os = "linux")]
    {
        let _ = clean_ext;
        let out = std::process::Command::new("zenity")
            .args(["--file-selection"])
            .output()
            .map_err(|e| format!("Install zenity or paste path directly: {e}"))?;
        if !out.status.success() {
            return Ok(None);
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if s.is_empty() { None } else { Some(s) })
    }
}

pub fn list_content_items(instance_dir: &Path, category: &str) -> Result<Vec<ContentItem>, String> {
    let cat = validate_category(category)?;
    let dir = instance_dir.join(cat);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let locks = load_mod_locks(instance_dir);
    let origins = load_mod_origins(instance_dir);
    let mut items = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("Failed to read {cat}: {e}"))?;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') {
            continue;
        }
        let enabled = !file_name.ends_with(".disabled");
        let display_name = file_name
            .strip_suffix(".disabled")
            .unwrap_or(&file_name)
            .to_string();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        let jar_meta = if cat == "mods"
            && !meta.is_dir()
            && display_name.to_ascii_lowercase().ends_with(".jar")
        {
            extract_jar_mod_meta(&entry.path())
        } else {
            JarModMeta::default()
        };
        let origin = origins.get(&display_name);
        let locked = locks.contains(&display_name) || locks.contains(&file_name);
        items.push(ContentItem {
            file_name,
            display_name,
            enabled,
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_dir() { 0 } else { meta.len() },
            modified_secs,
            title: jar_meta.title,
            version: jar_meta.version,
            provider: origin.map(|o| o.provider.clone()).or(jar_meta.provider),
            icon_data_url: jar_meta.icon_data_url,
            homepage: origin.and_then(|o| o.homepage.clone()).or(jar_meta.homepage),
            locked,
        });
    }
    items.sort_by(|a, b| {
        let la = a.title.as_deref().unwrap_or(&a.display_name);
        let lb = b.title.as_deref().unwrap_or(&b.display_name);
        crate::string_utils::natural_compare(la, lb, false)
    });
    Ok(items)
}

pub fn toggle_content_item(
    instance_dir: &Path,
    category: &str,
    file_name: &str,
) -> Result<String, String> {
    let cat = validate_category(category)?;
    if !matches!(cat, "mods" | "resourcepacks" | "shaderpacks" | "datapacks") {
        return Err(format!("Toggling is not supported for {cat}"));
    }
    let dir = instance_dir.join(cat);
    let src = resolve_child_strict(&dir, file_name)?;
    let next_name = if let Some(stripped) = file_name.strip_suffix(".disabled") {
        stripped.to_string()
    } else {
        format!("{file_name}.disabled")
    };
    if !is_safe_single_segment_name(&next_name) {
        return Err("Invalid target filename".to_string());
    }
    let dst = src
        .parent()
        .ok_or("Missing parent directory")?
        .join(&next_name);
    if dst.exists() {
        return Err(format!("Target '{next_name}' already exists"));
    }
    std::fs::rename(&src, &dst).map_err(|e| format!("Failed to rename item: {e}"))?;
    Ok(next_name)
}

pub fn delete_content_item(
    instance_dir: &Path,
    category: &str,
    file_name: &str,
) -> Result<(), String> {
    let cat = validate_category(category)?;
    let dir = instance_dir.join(cat);
    let target = resolve_child_strict(&dir, file_name)?;
    let meta = std::fs::symlink_metadata(&target)
        .map_err(|e| format!("Failed to inspect target: {e}"))?;
    if meta.is_dir() {
        if cat != "saves" {
            return Err("Refusing to recursively delete non-world directory".to_string());
        }
        std::fs::remove_dir_all(&target).map_err(|e| format!("Failed to delete world: {e}"))?;
    } else {
        std::fs::remove_file(&target).map_err(|e| format!("Failed to delete file: {e}"))?;
    }
    Ok(())
}

fn bisect_state_path(instance_dir: &Path) -> PathBuf {
    instance_dir.join(BISECT_STATE_FILE)
}

fn save_bisect_state(instance_dir: &Path, state: &ModBisectState) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize bisect state: {e}"))?;
    let path = bisect_state_path(instance_dir);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Failed to write bisect state: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Failed to commit bisect state: {e}"))?;
    Ok(())
}

pub fn bisect_status(instance_dir: &Path) -> Result<Option<ModBisectState>, String> {
    let path = bisect_state_path(instance_dir);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read bisect state: {e}"))?;
    let state: ModBisectState =
        serde_json::from_str(&raw).map_err(|e| format!("Corrupted bisect state: {e}"))?;
    Ok(Some(state))
}

fn apply_mod_enabled_set(mods_dir: &Path, managed_mods: &[String], enable_set: &BTreeSet<String>) -> Result<(), String> {
    for base_name in managed_mods {
        if !is_safe_single_segment_name(base_name) {
            return Err(format!("Unsafe mod filename in bisect state: {base_name}"));
        }
        let enabled_path = mods_dir.join(base_name);
        let disabled_path = mods_dir.join(format!("{base_name}.disabled"));
        let want_enabled = enable_set.contains(base_name);

        if want_enabled && !enabled_path.exists() && disabled_path.exists() {
            let src = resolve_child_strict(mods_dir, &format!("{base_name}.disabled"))?;
            std::fs::rename(&src, &enabled_path)
                .map_err(|e| format!("Failed to enable {base_name}: {e}"))?;
        } else if !want_enabled && enabled_path.exists() && !disabled_path.exists() {
            let src = resolve_child_strict(mods_dir, base_name)?;
            std::fs::rename(&src, &disabled_path)
                .map_err(|e| format!("Failed to disable {base_name}: {e}"))?;
        }
    }
    Ok(())
}

pub fn bisect_start(instance_dir: &Path, pinned: Vec<String>) -> Result<ModBisectState, String> {
    if bisect_status(instance_dir)?.is_some() {
        return Err("A Mod Bisect session is already active. Restore it first.".to_string());
    }
    let mods_dir = instance_dir.join("mods");
    if !mods_dir.is_dir() {
        return Err("Instance mods/ directory does not exist.".to_string());
    }
    let enabled_mods: Vec<String> = list_content_items(instance_dir, "mods")?
        .into_iter()
        .filter(|m| !m.is_dir && m.enabled && m.file_name.to_ascii_lowercase().ends_with(".jar"))
        .map(|m| m.file_name)
        .collect();
    if enabled_mods.len() < 2 {
        return Err("Need at least 2 enabled .jar mods to run Mod Bisect.".to_string());
    }
    let valid_pinned: Vec<String> = pinned
        .into_iter()
        .filter(|p| enabled_mods.contains(p))
        .collect();
    let state = ModBisectState::start(enabled_mods, valid_pinned);
    if state.outcome == BisectOutcome::NoSuspectFound {
        return Err("All mods are pinned; unpin at least one mod to bisect.".to_string());
    }
    save_bisect_state(instance_dir, &state)?;
    let enable_set: BTreeSet<String> = state.currently_enabled().into_iter().collect();
    apply_mod_enabled_set(&mods_dir, &state.original_enabled, &enable_set)?;
    Ok(state)
}

pub fn bisect_step(instance_dir: &Path, crashed: bool) -> Result<ModBisectState, String> {
    let mut state = bisect_status(instance_dir)?
        .ok_or("No active Mod Bisect session found.")?;
    state.record_result(crashed);
    let mods_dir = instance_dir.join("mods");
    let enable_set: BTreeSet<String> = state.currently_enabled().into_iter().collect();
    apply_mod_enabled_set(&mods_dir, &state.original_enabled, &enable_set)?;
    save_bisect_state(instance_dir, &state)?;
    Ok(state)
}

pub fn bisect_restore(instance_dir: &Path) -> Result<(), String> {
    let state = bisect_status(instance_dir)?
        .ok_or("No active Mod Bisect session found.")?;
    let mods_dir = instance_dir.join("mods");
    let restore_set: BTreeSet<String> = state.restore_list().iter().cloned().collect();
    apply_mod_enabled_set(&mods_dir, state.restore_list(), &restore_set)?;
    let _ = std::fs::remove_file(bisect_state_path(instance_dir));
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("Failed to create dir: {e}"))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| format!("Failed to read dir: {e}"))?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "natives" || name == ".prismfork_instance" || name == BISECT_STATE_FILE {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let out = dst.join(&name);
        if meta.is_dir() {
            copy_dir_recursive(&entry.path(), &out)?;
        } else if meta.is_file() {
            std::fs::copy(entry.path(), &out)
                .map_err(|e| format!("Failed to copy {name}: {e}"))?;
        }
    }
    Ok(())
}

pub async fn copy_instance_dir(
    src_dir: &Path,
    instances_root: &Path,
    new_id: &str,
    new_name: &str,
) -> Result<PathBuf, String> {
    let dst_dir = ensure_instance_dir(instances_root, new_id, new_name).await?;
    let src_clone = src_dir.to_path_buf();
    let dst_clone = dst_dir.clone();
    tokio::task::spawn_blocking(move || copy_dir_recursive(&src_clone, &dst_clone))
        .await
        .map_err(|e| e.to_string())??;
    Ok(dst_dir)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub include_saves: bool,
    pub include_options_txt: bool,
    pub include_screenshots: bool,
    pub include_mods: bool,
    pub include_config: bool,
    pub include_packs: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            include_saves: false,
            include_options_txt: true,
            include_screenshots: false,
            include_mods: true,
            include_config: true,
            include_packs: true,
        }
    }
}

fn add_dir_to_zip<W: Write + Seek>(
    zw: &mut zip::ZipWriter<W>,
    current_dir: &Path,
    prefix: &str,
) -> Result<(), String> {
    if !current_dir.is_dir() {
        return Ok(());
    }
    let opts = zip::write::SimpleFileOptions::default();
    for entry in std::fs::read_dir(current_dir)
        .map_err(|e| format!("Failed to read dir for export: {e}"))?
        .flatten()
    {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if !crate::archive_path::is_safe_relative_archive_path(&rel) {
            continue;
        }
        if meta.is_dir() {
            add_dir_to_zip(zw, &path, &rel)?;
        } else if meta.is_file() {
            zw.start_file(&rel, opts)
                .map_err(|e| format!("Zip write error: {e}"))?;
            let mut f = std::fs::File::open(&path)
                .map_err(|e| format!("Failed to open file for export: {e}"))?;
            std::io::copy(&mut f, zw).map_err(|e| format!("Zip copy error: {e}"))?;
        }
    }
    Ok(())
}

/// Exports selected directories and `options.txt` from an instance into a `.zip` archive.
pub fn export_instance_zip_with_options(
    instance_dir: &Path,
    output_zip: &Path,
    opts: &ExportOptions,
) -> Result<PathBuf, String> {
    if let Some(parent) = output_zip.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create export dir: {e}"))?;
    }
    let out_file = std::fs::File::create(output_zip)
        .map_err(|e| format!("Failed to create export archive: {e}"))?;
    let mut zw = zip::ZipWriter::new(out_file);

    let mut include_dirs: Vec<&str> = Vec::new();
    if opts.include_mods {
        include_dirs.push("mods");
    }
    if opts.include_config {
        include_dirs.push("config");
    }
    if opts.include_packs {
        include_dirs.extend_from_slice(&["resourcepacks", "shaderpacks", "datapacks"]);
    }
    if opts.include_saves {
        include_dirs.push("saves");
    }
    if opts.include_screenshots {
        include_dirs.push("screenshots");
    }

    for sub in include_dirs {
        let dir = instance_dir.join(sub);
        if dir.is_dir() {
            add_dir_to_zip(&mut zw, &dir, sub)?;
        }
    }
    if opts.include_options_txt {
        let options_txt = instance_dir.join("options.txt");
        if options_txt.is_file() {
            let zopts = zip::write::SimpleFileOptions::default();
            zw.start_file("options.txt", zopts)
                .map_err(|e| format!("Zip write error: {e}"))?;
            let mut f = std::fs::File::open(&options_txt)
                .map_err(|e| format!("Failed to open options.txt: {e}"))?;
            std::io::copy(&mut f, &mut zw).map_err(|e| format!("Zip copy error: {e}"))?;
        }
    }

    zw.finish().map_err(|e| format!("Zip finalize error: {e}"))?;
    Ok(output_zip.to_path_buf())
}

/// Exports mods, config, packs, and `options.txt` from an instance into a `.zip` archive.
pub fn export_instance_zip(instance_dir: &Path, output_zip: &Path) -> Result<PathBuf, String> {
    export_instance_zip_with_options(instance_dir, output_zip, &ExportOptions::default())
}

pub fn read_log_tail(log_path: &Path) -> Result<String, String> {
    if !log_path.is_file() {
        return Ok(String::new());
    }
    let mut file = std::fs::File::open(log_path)
        .map_err(|e| format!("Failed to open log file: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("Failed to read log metadata: {e}"))?
        .len();
    let start = len.saturating_sub(MAX_LOG_TAIL_BYTES);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("Failed to seek log file: {e}"))?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read log file: {e}"))?;
    let raw = String::from_utf8_lossy(&buf);
    Ok(crate::logs::anonymize_log(&raw))
}

pub fn open_folder_native(path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err("Folder does not exist.".to_string());
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn()
        .map_err(|e| format!("Failed to open folder: {e}"))?;
    Ok(())
}

/// Opens an existing local file with the OS default handler without shell interpolation.
pub fn open_file_native(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("File does not exist.".to_string());
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("shell32.dll,ShellExec_RunDLL").arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn()
        .map_err(|e| format!("Failed to open file: {e}"))?;
    Ok(())
}

/// Opens a strictly validated `https://` URL in the default browser without shell interpolation.
pub fn open_https_url_native(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed.len() > 2048
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F)
    {
        return Err("Only safe https:// URLs can be opened.".to_string());
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32.exe");
        c.args(["url.dll,FileProtocolHandler", trimmed]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(trimmed);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(trimmed);
        c
    };
    cmd.spawn()
        .map_err(|e| format!("Failed to open URL: {e}"))?;
    Ok(())
}

const MAX_CUSTOM_ICON_BYTES: u64 = 2 * 1024 * 1024;
const ALLOWED_ICON_EXTS: &[&str] = &["svg", "png", "ico", "gif", "jpg", "jpeg", "webp"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomIconEntry {
    pub key: String,
    pub file_name: String,
    pub category: String, // "modpacks" | "custom"
    pub data_url: String,
}

fn custom_icon_mime(ext: &str) -> Option<&'static str> {
    match ext {
        "svg" => Some("image/svg+xml"),
        "png" => Some("image/png"),
        "ico" => Some("image/x-icon"),
        "gif" => Some("image/gif"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn classify_custom_icon(key: &str) -> &'static str {
    let lower = key.to_ascii_lowercase();
    if lower.starts_with("curseforge_")
        || lower.starts_with("modrinth_")
        || lower.starts_with("ftb_")
        || lower.starts_with("technic_")
        || lower.starts_with("atl_")
    {
        "modpacks"
    } else {
        "custom"
    }
}

fn read_custom_icon_entry(path: &Path) -> Option<CustomIconEntry> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_CUSTOM_ICON_BYTES {
        return None;
    }
    let file_name = path.file_name()?.to_str()?.to_string();
    if !is_safe_single_segment_name(&file_name) {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = custom_icon_mime(&ext)?;
    let key = path.file_stem()?.to_str()?.to_string();
    if key.is_empty() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() as u64 > MAX_CUSTOM_ICON_BYTES {
        return None;
    }
    let data_url = format!("data:{mime};base64,{}", base64_encode(&bytes));
    Some(CustomIconEntry {
        category: classify_custom_icon(&key).to_string(),
        key,
        file_name,
        data_url,
    })
}

pub fn list_custom_icons(icons_dir: &Path) -> Vec<CustomIconEntry> {
    if !icons_dir.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(icons_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if let Some(item) = read_custom_icon_entry(&entry.path()) {
            out.push(item);
        }
    }
    out.sort_by_key(|i| i.key.to_ascii_lowercase());
    out
}

pub fn install_custom_icon(icons_dir: &Path, src_path: &Path) -> Result<CustomIconEntry, String> {
    let meta = std::fs::metadata(src_path).map_err(|e| format!("Cannot read icon file: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a file.".to_string());
    }
    if meta.len() == 0 || meta.len() > MAX_CUSTOM_ICON_BYTES {
        return Err("Icon file must be between 1 byte and 2 MB.".to_string());
    }
    let file_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid icon file name.".to_string())?;
    if !is_safe_single_segment_name(file_name) {
        return Err(format!("Unsafe icon file name: {file_name}"));
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| "Icon file must have an image extension.".to_string())?;
    if !ALLOWED_ICON_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "Unsupported icon extension '.{ext}'. Allowed: {}",
            ALLOWED_ICON_EXTS.join(", ")
        ));
    }
    std::fs::create_dir_all(icons_dir)
        .map_err(|e| format!("Failed to create icons directory: {e}"))?;
    let canon_root = std::fs::canonicalize(icons_dir)
        .map_err(|e| format!("Failed to resolve icons directory: {e}"))?;
    let dest = canon_root.join(file_name);
    if dest.parent() != Some(canon_root.as_path()) {
        return Err("Target icon path escaped icons directory.".to_string());
    }
    std::fs::copy(src_path, &dest).map_err(|e| format!("Failed to copy icon: {e}"))?;
    read_custom_icon_entry(&dest).ok_or_else(|| "Failed to read installed icon.".to_string())
}

pub fn delete_custom_icon(icons_dir: &Path, key: &str) -> Result<(), String> {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\', ':', '\0']) || trimmed == ".." {
        return Err("Invalid icon key.".to_string());
    }
    if !icons_dir.is_dir() {
        return Err("Icon not found.".to_string());
    }
    let canon_root = std::fs::canonicalize(icons_dir)
        .map_err(|e| format!("Failed to resolve icons directory: {e}"))?;
    let entries = std::fs::read_dir(&canon_root)
        .map_err(|e| format!("Failed to list icons directory: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let stem_matches = p
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(trimmed));
        let name_matches = p
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(trimmed));
        if stem_matches || name_matches {
            let canon_file = std::fs::canonicalize(&p)
                .map_err(|e| format!("Failed to resolve icon file: {e}"))?;
            if canon_file.parent() != Some(canon_root.as_path()) {
                return Err("Refused to delete file outside icons directory.".to_string());
            }
            std::fs::remove_file(&canon_file)
                .map_err(|e| format!("Failed to delete icon: {e}"))?;
            return Ok(());
        }
    }
    Err(format!("Custom icon '{trimmed}' not found."))
}

/// Creates a desktop shortcut launcher script/file for an instance without shell interpolation.
pub fn create_desktop_shortcut(
    desktop_dir: &Path,
    instance_id: &str,
    instance_name: &str,
    exe_path: &Path,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(desktop_dir)
        .map_err(|e| format!("Failed to access Desktop directory: {e}"))?;
    let slug = safe_instance_slug(instance_name);
    #[cfg(not(target_os = "macos"))]
    let clean_name: String = instance_name
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .take(64)
        .collect();

    #[cfg(windows)]
    {
        let lnk_path = desktop_dir.join(format!("PrismFork-{slug}.lnk"));
        let script = concat!(
            "$ws = New-Object -ComObject WScript.Shell; ",
            "$sc = $ws.CreateShortcut($env:PF_LNK); ",
            "$sc.TargetPath = $env:PF_EXE; ",
            "$sc.Arguments = '--launch-instance ' + $env:PF_ID; ",
            "$sc.Description = $env:PF_NAME; ",
            "$sc.Save()"
        );
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("PF_LNK", &lnk_path)
            .env("PF_EXE", exe_path)
            .env("PF_ID", instance_id)
            .env("PF_NAME", &clean_name)
            .status()
            .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
        if !status.success() {
            return Err("PowerShell failed to create desktop shortcut.".to_string());
        }
        Ok(lnk_path)
    }

    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = desktop_dir.join(format!("PrismFork-{slug}.command"));
        let exe_escaped = exe_path.to_string_lossy().replace('\'', "'\\''");
        let id_escaped = instance_id.replace('\'', "'\\''");
        let content = format!("#!/bin/sh\nexec '{exe_escaped}' --launch-instance '{id_escaped}'\n");
        std::fs::write(&path, content).map_err(|e| format!("Failed to write shortcut: {e}"))?;
        let mut perms = std::fs::metadata(&path)
            .map_err(|e| format!("Failed to stat shortcut: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms)
            .map_err(|e| format!("Failed to chmod shortcut: {e}"))?;
        Ok(path)
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = desktop_dir.join(format!("PrismFork-{slug}.desktop"));
        let exe_str = exe_path.to_string_lossy().replace(['\r', '\n'], "");
        let content = format!(
            "[Desktop Entry]\nType=Application\nName={clean_name}\nExec=\"{exe_str}\" --launch-instance \"{instance_id}\"\nTerminal=false\nCategories=Game;\n"
        );
        std::fs::write(&path, content).map_err(|e| format!("Failed to write shortcut: {e}"))?;
        let mut perms = std::fs::metadata(&path)
            .map_err(|e| format!("Failed to stat shortcut: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms)
            .map_err(|e| format!("Failed to chmod shortcut: {e}"))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_single_segment_filenames() {
        assert!(is_safe_single_segment_name("sodium.jar"));
        assert!(is_safe_single_segment_name("sodium.jar.disabled"));
        assert!(!is_safe_single_segment_name(""));
        assert!(!is_safe_single_segment_name(".."));
        assert!(!is_safe_single_segment_name("../evil.jar"));
        assert!(!is_safe_single_segment_name("a/b.jar"));
        assert!(!is_safe_single_segment_name("C:evil"));
    }

    #[test]
    fn toggles_bisects_restores_and_exports_instance() {
        let root = std::env::temp_dir().join(format!("prismfork_ops_{}", uuid::Uuid::new_v4()));
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("api.jar"), b"api").unwrap();
        std::fs::write(mods.join("a.jar"), b"a").unwrap();
        std::fs::write(mods.join("bad.jar"), b"bad").unwrap();
        std::fs::write(root.join("options.txt"), b"fov:1.0\n").unwrap();

        let next = toggle_content_item(&root, "mods", "a.jar").unwrap();
        assert_eq!(next, "a.jar.disabled");
        let back = toggle_content_item(&root, "mods", &next).unwrap();
        assert_eq!(back, "a.jar");

        let s = bisect_start(&root, vec!["api.jar".to_string()]).unwrap();
        assert!(mods.join("api.jar").is_file());
        let mut cur = s;
        while cur.outcome == BisectOutcome::InProgress {
            let crashed = mods.join("bad.jar").is_file();
            cur = bisect_step(&root, crashed).unwrap();
        }
        assert_eq!(cur.outcome, BisectOutcome::FoundSuspect("bad.jar".to_string()));
        bisect_restore(&root).unwrap();
        assert!(mods.join("api.jar").is_file());
        assert!(mods.join("a.jar").is_file());
        assert!(mods.join("bad.jar").is_file());
        assert!(!bisect_state_path(&root).exists());

        let zip_out = root.join("export.zip");
        export_instance_zip(&root, &zip_out).unwrap();
        assert!(zip_out.is_file());
        let zf = std::fs::File::open(&zip_out).unwrap();
        let archive = zip::ZipArchive::new(zf).unwrap();
        assert!(archive.len() >= 4);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extracts_fabric_mod_meta_and_png_icon() {
        let root = std::env::temp_dir().join(format!("prismfork_jar_{}", uuid::Uuid::new_v4()));
        let mods = root.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let jar_path = mods.join("demo-1.0.jar");
        let f = std::fs::File::create(&jar_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("fabric.mod.json", opts).unwrap();
        zw.write_all(br#"{"id":"demo","name":"Demo Mod","version":"1.2.3","icon":"icon.png"}"#)
            .unwrap();
        zw.start_file("icon.png", opts).unwrap();
        zw.write_all(b"\x89PNG\r\n\x1a\nfake").unwrap();
        zw.finish().unwrap();

        let items = list_content_items(&root, "mods").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title.as_deref(), Some("Demo Mod"));
        assert_eq!(items[0].version.as_deref(), Some("1.2.3"));
        assert_eq!(items[0].provider.as_deref(), Some("Fabric"));
        assert!(items[0]
            .icon_data_url
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/png;base64,")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn installs_lists_and_deletes_custom_icon() {
        let root = std::env::temp_dir().join(format!("prismfork_icons_{}", uuid::Uuid::new_v4()));
        let icons_dir = root.join("icons");
        let src_dir = root.join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src_icon = src_dir.join("modrinth_demo.png");
        std::fs::write(&src_icon, b"\x89PNG\r\n\x1a\nicon").unwrap();

        let bad_ext = src_dir.join("bad.exe");
        std::fs::write(&bad_ext, b"nope").unwrap();
        assert!(install_custom_icon(&icons_dir, &bad_ext).is_err());

        let added = install_custom_icon(&icons_dir, &src_icon).unwrap();
        assert_eq!(added.key, "modrinth_demo");
        assert_eq!(added.category, "modpacks");
        assert!(added.data_url.starts_with("data:image/png;base64,"));

        let list = list_custom_icons(&icons_dir);
        assert_eq!(list.len(), 1);
        assert!(delete_custom_icon(&icons_dir, "../evil").is_err());
        delete_custom_icon(&icons_dir, "modrinth_demo").unwrap();
        assert!(list_custom_icons(&icons_dir).is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn exports_with_options_and_enforces_safe_zip_paths() {
        let root = std::env::temp_dir().join(format!("prismfork_exp_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("mods")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("resourcepacks")).unwrap();
        std::fs::create_dir_all(root.join("saves").join("world1")).unwrap();
        std::fs::create_dir_all(root.join("screenshots")).unwrap();

        std::fs::write(root.join("mods").join("a.jar"), b"mod").unwrap();
        std::fs::write(root.join("config").join("a.toml"), b"cfg").unwrap();
        std::fs::write(root.join("resourcepacks").join("rp.zip"), b"rp").unwrap();
        std::fs::write(root.join("saves").join("world1").join("level.dat"), b"w").unwrap();
        std::fs::write(root.join("screenshots").join("s.png"), b"img").unwrap();
        std::fs::write(root.join("options.txt"), b"fov:1.0\n").unwrap();

        let opts = ExportOptions {
            include_saves: true,
            include_options_txt: false,
            include_screenshots: false,
            include_mods: true,
            include_config: false,
            include_packs: false,
        };
        let zip_out = root.join("selective.zip");
        export_instance_zip_with_options(&root, &zip_out, &opts).unwrap();

        let zf = std::fs::File::open(&zip_out).unwrap();
        let mut archive = zip::ZipArchive::new(zf).unwrap();
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let name = archive.by_index(i).unwrap().name().to_string();
            assert!(crate::archive_path::is_safe_relative_archive_path(&name));
            names.push(name);
        }
        assert!(names.contains(&"mods/a.jar".to_string()));
        assert!(names.contains(&"saves/world1/level.dat".to_string()));
        assert!(!names.contains(&"config/a.toml".to_string()));
        assert!(!names.contains(&"resourcepacks/rp.zip".to_string()));
        assert!(!names.contains(&"screenshots/s.png".to_string()));
        assert!(!names.contains(&"options.txt".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }
}
