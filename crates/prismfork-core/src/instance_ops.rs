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
const EXPORT_INCLUDE_DIRS: &[&str] = &["mods", "config", "resourcepacks", "shaderpacks", "datapacks"];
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
        items.push(ContentItem {
            file_name,
            display_name,
            enabled,
            is_dir: meta.is_dir(),
            size_bytes: if meta.is_dir() { 0 } else { meta.len() },
            modified_secs,
        });
    }
    items.sort_by(|a, b| {
        crate::string_utils::natural_compare(&a.display_name, &b.display_name, false)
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

/// Exports mods, config, packs, and `options.txt` from an instance into a `.zip` archive.
pub fn export_instance_zip(instance_dir: &Path, output_zip: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = output_zip.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create export dir: {e}"))?;
    }
    let out_file = std::fs::File::create(output_zip)
        .map_err(|e| format!("Failed to create export archive: {e}"))?;
    let mut zw = zip::ZipWriter::new(out_file);

    for sub in EXPORT_INCLUDE_DIRS {
        let dir = instance_dir.join(sub);
        if dir.is_dir() {
            add_dir_to_zip(&mut zw, &dir, sub)?;
        }
    }
    let options_txt = instance_dir.join("options.txt");
    if options_txt.is_file() {
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("options.txt", opts)
            .map_err(|e| format!("Zip write error: {e}"))?;
        let mut f = std::fs::File::open(&options_txt)
            .map_err(|e| format!("Failed to open options.txt: {e}"))?;
        std::io::copy(&mut f, &mut zw).map_err(|e| format!("Zip copy error: {e}"))?;
    }

    zw.finish().map_err(|e| format!("Zip finalize error: {e}"))?;
    Ok(output_zip.to_path_buf())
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
}
