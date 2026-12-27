// SPDX-License-Identifier: GPL-3.0-only
//! Cross-platform Bedrock Edition version catalog, runtime detection, package
//! installation (Windows UWP/GDK), and launch orchestrator reusing `crate::bedrock`.

use crate::bedrock::{self, ParsedBedrockEntry, WinrtScannedPackage};
use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

pub const BEDROCK_RELEASE_FAMILY: &str = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
pub const BEDROCK_PREVIEW_FAMILY: &str = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";
const STORE_FAMILY_ALIAS: &str = "Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe";
const BEDROCK_META_FILE: &str = "bedrock.json";
const GDK_CACHE_TTL_SECS: u64 = 6 * 3600;
const GDK_CATALOG_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://gh-proxy.org/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
    "https://gh.bibk.top/https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json",
];
const EMBEDDED_UWP_VERSIONS: &[u8] = include_bytes!("../assets/uwp_versions.json");

#[cfg(windows)]
const WINDOWS_UPDATE_ENDPOINT: &str =
    "https://fe3.delivery.mp.microsoft.com/ClientWebService/client.asmx";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BedrockRuntimeStatus {
    pub os: String,
    pub available: bool,
    pub backend: String,
    pub detail: String,
    pub packages: Vec<WinrtScannedPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BedrockCatalogEntry {
    pub version: String,
    pub channel: String,
    pub package_family_name: String,
    pub is_installed: bool,
    pub is_gdk: bool,
    pub is_uwp: bool,
    pub install_location: String,
    pub package_full_name: String,
    pub is_registered: bool,
    pub is_development_mode: bool,
    pub download_urls: Vec<String>,
    pub md5: String,
    pub update_id: String,
    pub timestamp: i64,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BedrockInstanceMeta {
    pub package_family_name: String,
    pub channel: String,
    pub version: String,
    pub is_uwp: bool,
    pub is_gdk: bool,
    pub install_location: String,
}

pub fn is_supported_family(family: &str) -> bool {
    family.eq_ignore_ascii_case(BEDROCK_RELEASE_FAMILY)
        || family.eq_ignore_ascii_case(BEDROCK_PREVIEW_FAMILY)
        || family.eq_ignore_ascii_case(STORE_FAMILY_ALIAS)
}

pub fn channel_for_family(family: &str) -> &'static str {
    if family.eq_ignore_ascii_case(BEDROCK_PREVIEW_FAMILY)
        || family.eq_ignore_ascii_case(STORE_FAMILY_ALIAS)
    {
        "Preview"
    } else {
        "Release"
    }
}

fn channel_sort_rank(channel: &str) -> u8 {
    if channel.eq_ignore_ascii_case("Release") {
        0
    } else if channel.eq_ignore_ascii_case("Preview") {
        1
    } else if channel.eq_ignore_ascii_case("Beta") {
        2
    } else {
        3
    }
}

fn canonical_path_key(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("/??/") {
        s = rest.to_string();
    }
    while s.ends_with('/') {
        s.pop();
    }
    s.to_ascii_lowercase()
}

fn find_file_case_insensitive(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return Some(p);
        }
    }
    None
}

fn has_bedrock_exe(dir: &Path) -> bool {
    find_file_case_insensitive(dir, "Minecraft.Windows.exe").is_some()
        || find_file_case_insensitive(dir, "Minecraft.Win10.DX11.exe").is_some()
}

fn extract_xml_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let bytes = attrs.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &attrs[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
            continue;
        }
        let quote = bytes[i];
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let val = &attrs[val_start..i];
        if i < bytes.len() {
            i += 1;
        }
        if name == key {
            return Some(val);
        }
    }
    None
}

fn parse_identity_from_xml(xml: &str) -> Option<(String, String)> {
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find("<Identity") {
        let tag_start = pos + rel + "<Identity".len();
        let next = xml.as_bytes().get(tag_start).copied()?;
        if !next.is_ascii_whitespace() && next != b'>' && next != b'/' {
            pos = tag_start;
            continue;
        }
        let end_rel = xml[tag_start..].find('>')?;
        let attrs = &xml[tag_start..tag_start + end_rel];
        let id_name = extract_xml_attr(attrs, "Name")?.trim().to_string();
        let version = extract_xml_attr(attrs, "Version")?.trim().to_string();
        if !id_name.is_empty() && !version.is_empty() {
            return Some((id_name, version));
        }
        pos = tag_start + end_rel + 1;
    }
    None
}

fn inspect_install_dir(dir: &Path) -> Option<BedrockCatalogEntry> {
    if !dir.is_dir() || !has_bedrock_exe(dir) {
        return None;
    }
    let gdk_cfg = find_file_case_insensitive(dir, "MicrosoftGame.Config");
    let appx_xml = find_file_case_insensitive(dir, "AppxManifest.xml");
    let (is_gdk, is_uwp, xml_path) = if let Some(p) = gdk_cfg {
        (true, false, p)
    } else {
        (false, true, appx_xml?)
    };
    let xml = std::fs::read_to_string(&xml_path).ok()?;
    let (id_name, version) = parse_identity_from_xml(&xml)?;
    let family = if id_name.eq_ignore_ascii_case("Microsoft.MinecraftUWP") {
        BEDROCK_RELEASE_FAMILY
    } else if id_name.eq_ignore_ascii_case("Microsoft.MinecraftWindowsBeta") {
        BEDROCK_PREVIEW_FAMILY
    } else {
        return None;
    };
    Some(BedrockCatalogEntry {
        version,
        channel: channel_for_family(family).to_string(),
        package_family_name: family.to_string(),
        is_installed: true,
        is_gdk,
        is_uwp,
        install_location: dir.to_string_lossy().to_string(),
        package_full_name: String::new(),
        is_registered: false,
        is_development_mode: false,
        download_urls: Vec::new(),
        md5: String::new(),
        update_id: String::new(),
        timestamp: 0,
        recommended: false,
    })
}

fn collect_local_candidate_dirs(data_dir: &Path) -> Vec<PathBuf> {
    fn push_subdirs(dirs: &mut Vec<PathBuf>, parent: PathBuf) {
        if let Ok(entries) = std::fs::read_dir(&parent) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                }
            }
        }
    }

    let mut dirs = Vec::new();
    push_subdirs(&mut dirs, data_dir.join("bedrock").join("versions"));

    #[cfg(windows)]
    {
        for drive in b'C'..=b'Z' {
            let xbox = PathBuf::from(format!("{}:\\XboxGames", drive as char));
            if !xbox.is_dir() {
                continue;
            }
            if let Ok(entries) = std::fs::read_dir(&xbox) {
                for e in entries.flatten() {
                    let game = e.path();
                    if !game.is_dir() {
                        continue;
                    }
                    let content = game.join("Content");
                    if content.is_dir() {
                        dirs.push(content);
                    }
                    dirs.push(game);
                }
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            push_subdirs(
                &mut dirs,
                PathBuf::from(local).join("LeviLauncher").join("Instances"),
            );
        }
        if let Some(roaming) = std::env::var_os("APPDATA") {
            let r = PathBuf::from(roaming);
            push_subdirs(&mut dirs, r.join("LeviLauncher").join("versions"));
            push_subdirs(&mut dirs, r.join(".minecraft_bedrock").join("versions"));
            if let Ok(bytes) = std::fs::read(r.join("LeviLauncher").join("config.json"))
                && let Ok(doc) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && let Some(base) = doc.get("base_root").and_then(serde_json::Value::as_str)
            {
                let b = PathBuf::from(base.trim());
                push_subdirs(&mut dirs, b.join("Instances"));
                push_subdirs(&mut dirs, b.join("versions"));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let sup = PathBuf::from(home).join("Library").join("Application Support");
            push_subdirs(&mut dirs, sup.join("LeviLauncher").join("versions"));
            push_subdirs(
                &mut dirs,
                sup.join("LeviLauncher").join("minecraft").join("versions"),
            );
        }
    }

    dirs
}

#[cfg(not(windows))]
fn find_in_path(binary: &str) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}

pub fn scan_installed_packages(data_dir: &Path) -> Vec<BedrockCatalogEntry> {
    let mut packages = Vec::new();
    let mut seen_paths = HashSet::new();

    #[cfg(windows)]
    {
        for pkg in bedrock::scan_winrt_packages() {
            if !is_supported_family(&pkg.family_name) {
                continue;
            }
            let loc_path = PathBuf::from(&pkg.install_location);
            let has_gdk = find_file_case_insensitive(&loc_path, "MicrosoftGame.Config").is_some();
            seen_paths.insert(canonical_path_key(&pkg.install_location));
            packages.push(BedrockCatalogEntry {
                version: pkg.version,
                channel: channel_for_family(&pkg.family_name).to_string(),
                package_family_name: pkg.family_name,
                is_installed: true,
                is_gdk: has_gdk,
                is_uwp: !has_gdk,
                install_location: pkg.install_location,
                package_full_name: pkg.full_name,
                is_registered: true,
                is_development_mode: pkg.dev_mode,
                download_urls: Vec::new(),
                md5: String::new(),
                update_id: String::new(),
                timestamp: 0,
                recommended: false,
            });
        }
    }

    for candidate in collect_local_candidate_dirs(data_dir) {
        let key = canonical_path_key(&candidate.to_string_lossy());
        if key.is_empty() || seen_paths.contains(&key) {
            continue;
        }
        if let Some(entry) = inspect_install_dir(&candidate) {
            seen_paths.insert(key);
            packages.push(entry);
        }
    }

    #[cfg(target_os = "linux")]
    if packages.is_empty() {
        let runner = find_in_path("mcpelauncher-client").or_else(|| {
            let flatpak_ok = std::process::Command::new("flatpak")
                .args(["info", "io.mrarm.mcpelauncher"])
                .output()
                .is_ok_and(|o| o.status.success());
            flatpak_ok.then(|| "flatpak:io.mrarm.mcpelauncher".to_string())
        });
        if let Some(loc) = runner {
            packages.push(BedrockCatalogEntry {
                version: "1.0.0".to_string(),
                channel: "Release".to_string(),
                package_family_name: BEDROCK_RELEASE_FAMILY.to_string(),
                is_installed: true,
                is_gdk: true,
                is_uwp: false,
                install_location: loc,
                package_full_name: String::new(),
                is_registered: false,
                is_development_mode: false,
                download_urls: Vec::new(),
                md5: String::new(),
                update_id: String::new(),
                timestamp: 0,
                recommended: false,
            });
        }
    }

    packages
}

fn entry_from_catalog(cat: ParsedBedrockEntry) -> BedrockCatalogEntry {
    let channel = if cat.channel.is_empty() {
        channel_for_family(&cat.package_family_name).to_string()
    } else {
        cat.channel
    };
    BedrockCatalogEntry {
        version: cat.version,
        channel,
        package_family_name: cat.package_family_name,
        is_installed: false,
        is_gdk: cat.is_gdk,
        is_uwp: cat.is_uwp,
        install_location: String::new(),
        package_full_name: String::new(),
        is_registered: false,
        is_development_mode: false,
        download_urls: cat.download_urls,
        md5: cat.md5,
        update_id: cat.update_id,
        timestamp: cat.timestamp,
        recommended: false,
    }
}

pub fn merge_and_sort_catalog(
    installed: Vec<BedrockCatalogEntry>,
    catalog: Vec<ParsedBedrockEntry>,
) -> Vec<BedrockCatalogEntry> {
    let mut merged = Vec::with_capacity(catalog.len() + installed.len());
    let mut by_key_and_type: HashMap<String, usize> = HashMap::new();
    let mut by_key_any: HashMap<String, usize> = HashMap::new();

    for cat in catalog {
        if !is_supported_family(&cat.package_family_name) {
            continue;
        }
        let item = entry_from_catalog(cat);
        let idx = merged.len();
        let base_key = bedrock::canonical_version_key(&item.version, &item.channel);
        let plat = if item.is_gdk { ":gdk" } else { ":uwp" };
        by_key_and_type.entry(format!("{base_key}{plat}")).or_insert(idx);
        by_key_any.entry(base_key).or_insert(idx);
        merged.push(item);
    }

    let mut matched = HashSet::new();
    for inst in installed {
        if !is_supported_family(&inst.package_family_name) {
            continue;
        }
        let mut keys = vec![bedrock::canonical_version_key(&inst.version, &inst.channel)];
        if inst.channel.eq_ignore_ascii_case("Release") {
            keys.push(bedrock::canonical_version_key(&inst.version, "Beta"));
        }
        let plat = if inst.is_gdk {
            ":gdk"
        } else if inst.is_uwp {
            ":uwp"
        } else {
            ""
        };
        let mut match_idx = None;
        for k in &keys {
            if !plat.is_empty()
                && let Some(&i) = by_key_and_type.get(&format!("{k}{plat}"))
            {
                match_idx = Some(i);
                break;
            }
            if let Some(&i) = by_key_any.get(k) {
                match_idx = Some(i);
                break;
            }
        }
        if let Some(i) = match_idx
            && matched.insert(i)
        {
            let target = &mut merged[i];
            target.is_installed = true;
            target.install_location = inst.install_location;
            target.package_full_name = inst.package_full_name;
            target.is_registered = inst.is_registered;
            target.is_development_mode = inst.is_development_mode;
            if inst.is_gdk {
                target.is_gdk = true;
                target.is_uwp = false;
            } else if inst.is_uwp {
                target.is_uwp = true;
            }
        } else {
            merged.push(inst);
        }
    }

    merged.sort_by(|a, b| {
        if let Some(cmp) = bedrock::compare_bedrock_versions(&a.version, &b.version, 1000)
            && cmp != 0
        {
            return if cmp > 0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        b.is_installed
            .cmp(&a.is_installed)
            .then_with(|| channel_sort_rank(&a.channel).cmp(&channel_sort_rank(&b.channel)))
            .then_with(|| b.is_gdk.cmp(&a.is_gdk))
            .then_with(|| b.version.cmp(&a.version))
    });

    if let Some(idx) = merged
        .iter()
        .position(|e| e.is_installed && e.channel.eq_ignore_ascii_case("Release"))
        .or_else(|| merged.iter().position(|e| e.is_installed))
        .or_else(|| (!merged.is_empty()).then_some(0))
    {
        merged[idx].recommended = true;
    }

    merged
}

async fn fetch_gdk_catalog_cached(data_dir: &Path, force_refresh: bool) -> Vec<ParsedBedrockEntry> {
    let cache_path = data_dir
        .join("bedrock")
        .join("gdk_historical_versions.json");
    let cached_bytes = tokio::fs::read(&cache_path).await.ok();
    let cache_fresh = std::fs::metadata(&cache_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age.as_secs() < GDK_CACHE_TTL_SECS);

    if !force_refresh
        && cache_fresh
        && let Some(ref bytes) = cached_bytes
    {
        let parsed = bedrock::parse_gdk_catalog_json(bytes);
        if !parsed.is_empty() {
            return parsed;
        }
    }

    if let Ok(client) = http_client() {
        for url in GDK_CATALOG_URLS {
            let resp = client
                .get(*url)
                .timeout(Duration::from_secs(7))
                .send()
                .await;
            if let Ok(ok_resp) = resp
                && let Ok(checked) = ok_resp.error_for_status()
                && let Ok(bytes) = checked.bytes().await
            {
                let parsed = bedrock::parse_gdk_catalog_json(&bytes);
                if !parsed.is_empty() {
                    if let Some(parent) = cache_path.parent() {
                        let _ = tokio::fs::create_dir_all(parent).await;
                    }
                    let _ = tokio::fs::write(&cache_path, &bytes).await;
                    return parsed;
                }
            }
        }
    }

    cached_bytes
        .map(|b| bedrock::parse_gdk_catalog_json(&b))
        .unwrap_or_default()
}

pub async fn list_bedrock_versions(
    data_dir: &Path,
    force_refresh: bool,
) -> Vec<BedrockCatalogEntry> {
    let dir_clone = data_dir.to_path_buf();
    let installed = tokio::task::spawn_blocking(move || scan_installed_packages(&dir_clone))
        .await
        .unwrap_or_default();
    let mut catalog = fetch_gdk_catalog_cached(data_dir, force_refresh).await;
    catalog.extend(bedrock::parse_uwp_catalog_json(EMBEDDED_UWP_VERSIONS));
    merge_and_sort_catalog(installed, catalog)
}

pub fn save_bedrock_instance_meta(
    instance_dir: &Path,
    meta: &BedrockInstanceMeta,
) -> Result<(), String> {
    std::fs::create_dir_all(instance_dir)
        .map_err(|e| format!("Failed to create Bedrock instance folder: {e}"))?;
    let json = serde_json::to_vec_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(instance_dir.join(BEDROCK_META_FILE), json)
        .map_err(|e| format!("Failed to write bedrock.json: {e}"))
}

pub fn load_bedrock_instance_meta(instance_dir: &Path) -> Option<BedrockInstanceMeta> {
    let bytes = std::fs::read(instance_dir.join(BEDROCK_META_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(any(windows, test))]
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}

#[cfg(windows)]
fn run_powershell_hidden(script: &str, envs: &[(&str, &str)]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .creation_flags(0x08000000);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let mut detail = if !stderr.is_empty() { stderr } else { stdout };
    if detail.to_ascii_lowercase().contains("0x80073cff") {
        detail.push_str(
            "\nEnable Windows Developer Mode (Settings > Privacy & security > For developers) and retry.",
        );
    }
    if detail.to_ascii_lowercase().contains("0x80073cfb")
        || detail.to_ascii_lowercase().contains("0x80073d06")
    {
        detail.push_str(
            "\nA conflicting Minecraft Bedrock package is already registered. Back up LocalState\\games\\com.mojang and uninstall the conflicting package before retrying.",
        );
    }
    Err(if detail.is_empty() {
        format!("Windows package registration failed ({}).", out.status)
    } else {
        detail
    })
}

#[cfg(windows)]
struct ExpectedDigests<'a> {
    sha1: Option<&'a [u8]>,
    sha256: Option<&'a [u8]>,
    md5_hex: Option<&'a str>,
}

#[cfg(windows)]
fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|c| c.load(Ordering::Relaxed))
}

#[cfg(windows)]
async fn download_with_progress<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    digests: ExpectedDigests<'_>,
    label: &str,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(&str, u64, u64),
{
    use md5::{Digest as _, Md5};
    use sha1::Sha1;
    use sha2::Sha256;
    use tokio::io::AsyncWriteExt;

    if is_cancelled(cancel) {
        return Err("Bedrock installation cancelled.".to_string());
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| e.to_string())?;
    }
    let part = dest.with_extension("part");
    let _ = tokio::fs::remove_file(&part).await;

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download server returned error: {e}"))?;

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("Failed to create temp file: {e}"))?;
    let mut sha1_h = Sha1::new();
    let mut sha256_h = Sha256::new();
    let mut md5_h = Md5::new();
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download stream error: {e}"))?
    {
        if is_cancelled(cancel) {
            drop(file);
            let _ = tokio::fs::remove_file(&part).await;
            return Err("Bedrock installation cancelled.".to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed writing package: {e}"))?;
        if digests.sha1.is_some() {
            sha1_h.update(&chunk);
        }
        if digests.sha256.is_some() {
            sha256_h.update(&chunk);
        }
        if digests.md5_hex.is_some() {
            md5_h.update(&chunk);
        }
        downloaded += chunk.len() as u64;
        if downloaded - last_reported >= 2 * 1024 * 1024 || (total > 0 && downloaded == total) {
            on_progress(label, downloaded, total);
            last_reported = downloaded;
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    if is_cancelled(cancel) {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("Bedrock installation cancelled.".to_string());
    }

    if let Some(exp) = digests.sha1
        && sha1_h.finalize().as_slice() != exp
    {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("Downloaded package SHA-1 verification failed.".to_string());
    }
    if let Some(exp) = digests.sha256
        && sha256_h.finalize().as_slice() != exp
    {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("Downloaded package SHA-256 verification failed.".to_string());
    }
    if let Some(exp_hex) = digests.md5_hex.filter(|s| !s.is_empty())
        && !hex::encode(md5_h.finalize()).eq_ignore_ascii_case(exp_hex)
    {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("Downloaded GDK package MD5 verification failed.".to_string());
    }

    let _ = tokio::fs::remove_file(dest).await;
    tokio::fs::rename(&part, dest)
        .await
        .map_err(|e| format!("Failed finalizing package file: {e}"))
}

#[cfg(windows)]
fn extract_zip_safe(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    if dest_dir.exists() {
        let _ = std::fs::remove_dir_all(dest_dir);
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let file = std::fs::File::open(archive_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        if !crate::archive_path::is_safe_relative_archive_path(&name) {
            continue;
        }
        let target = dest_dir.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn remove_appx_packaging_metadata(dir: &Path) {
    for rel in [
        "AppxSignature.p7x",
        "AppxBlockMap.xml",
        "[Content_Types].xml",
        "AppxMetadata/CodeIntegrity.cat",
    ] {
        let p = dir.join(rel);
        if p.is_file() {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(windows)]
pub async fn install_bedrock_package<F>(
    data_dir: &Path,
    entry: &BedrockCatalogEntry,
    on_progress: F,
) -> Result<String, String>
where
    F: FnMut(&str, &str, u64, u64),
{
    install_bedrock_package_cancellable(data_dir, entry, None, on_progress).await
}

#[cfg(windows)]
pub async fn install_bedrock_package_cancellable<F>(
    data_dir: &Path,
    entry: &BedrockCatalogEntry,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(&str, &str, u64, u64),
{
    if is_cancelled(cancel) {
        return Err("Bedrock installation cancelled.".to_string());
    }
    let client = http_client().map_err(|e| e.to_string())?;
    let installers_dir = data_dir.join("bedrock").join("installers");
    tokio::fs::create_dir_all(&installers_dir)
        .await
        .map_err(|e| e.to_string())?;
    let chan_seg = bedrock::sanitize_folder_segment(&entry.channel);
    let ver_seg = bedrock::sanitize_folder_segment(&entry.version);
    let pkg_name = entry
        .package_family_name
        .split('_')
        .next()
        .unwrap_or("Microsoft.MinecraftUWP")
        .trim()
        .to_string();

    if entry.is_uwp {
        if entry.update_id.trim().is_empty() {
            return Err("Selected UWP version has no Microsoft Update package ID.".to_string());
        }
        on_progress(
            "resolve",
            &format!("Resolving download URL for Bedrock {} ({})...", entry.version, entry.channel),
            0,
            1,
        );
        let now = chrono::Utc::now();
        let soap = bedrock::build_windows_update_soap_request(
            &entry.update_id,
            WINDOWS_UPDATE_ENDPOINT,
            &uuid::Uuid::new_v4().to_string(),
            &now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            &(now + chrono::Duration::seconds(300))
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        );
        let xml = client
            .post(WINDOWS_UPDATE_ENDPOINT)
            .header("Content-Type", "application/soap+xml; charset=utf-8")
            .header(
                "User-Agent",
                "Windows-Update-Agent/10.0.19041.2546 Client-Protocol/1.81",
            )
            .body(soap)
            .send()
            .await
            .map_err(|e| format!("Failed to query Microsoft Update: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Microsoft Update error: {e}"))?
            .text()
            .await
            .map_err(|e| e.to_string())?;
        let loc = bedrock::parse_windows_update_location(&xml)
            .ok_or_else(|| format!("Microsoft Update returned no usable CDN URL for Bedrock {}.", entry.version))?;
        let digest = decode_base64(&loc.digest_b64)
            .ok_or_else(|| "Invalid file digest from Microsoft Update.".to_string())?;
        let (sha1_exp, sha256_exp) = if digest.len() == 32 {
            (None, Some(digest.as_slice()))
        } else if digest.len() == 20 {
            (Some(digest.as_slice()), None)
        } else {
            return Err("Unexpected Microsoft Update digest length.".to_string());
        };

        let appx_path = installers_dir.join(format!("Minecraft-UWP-{chan_seg}-{ver_seg}.appx"));
        let dl_label = format!("Downloading Bedrock {} ({})...", entry.version, entry.channel);
        download_with_progress(
            &client,
            &loc.url,
            &appx_path,
            ExpectedDigests {
                sha1: sha1_exp,
                sha256: sha256_exp,
                md5_hex: None,
            },
            &dl_label,
            cancel,
            |msg, cur, tot| on_progress("download", msg, cur, tot),
        )
        .await?;

        if is_cancelled(cancel) {
            let _ = tokio::fs::remove_file(&appx_path).await;
            return Err("Bedrock installation cancelled.".to_string());
        }

        let install_dir = data_dir
            .join("bedrock")
            .join("versions")
            .join(format!("{chan_seg}-{ver_seg}-uwp"));
        let stage_dir = install_dir.with_extension("staging");
        on_progress("extract", "Extracting UWP package...", 0, 1);
        let appx_clone = appx_path.clone();
        let stage_clone = stage_dir.clone();
        let install_clone = install_dir.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            extract_zip_safe(&appx_clone, &stage_clone)?;
            let bundle_xml = stage_clone.join("AppxMetadata").join("AppxBundleManifest.xml");
            if bundle_xml.is_file() {
                let xml_txt = std::fs::read_to_string(&bundle_xml).map_err(|e| e.to_string())?;
                let rel = bedrock::select_bundle_payload_appx(&xml_txt)
                    .ok_or_else(|| "AppxBundle has no x64/x86 application payload.".to_string())?;
                let nested = stage_clone.join(rel);
                if !nested.is_file() {
                    return Err("AppxBundle payload file is missing.".to_string());
                }
                let inner = install_clone.with_extension("inner");
                extract_zip_safe(&nested, &inner)?;
                let _ = std::fs::remove_dir_all(&stage_clone);
                let _ = std::fs::remove_dir_all(&install_clone);
                std::fs::rename(&inner, &install_clone).map_err(|e| e.to_string())?;
            } else {
                let _ = std::fs::remove_dir_all(&install_clone);
                std::fs::rename(&stage_clone, &install_clone).map_err(|e| e.to_string())?;
            }
            remove_appx_packaging_metadata(&install_clone);
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())??;

        let manifest = find_file_case_insensitive(&install_dir, "AppxManifest.xml")
            .ok_or_else(|| "Extracted package is missing AppxManifest.xml.".to_string())?;
        if !has_bedrock_exe(&install_dir) {
            return Err("Extracted package is missing Minecraft.Windows.exe.".to_string());
        }
        on_progress("register", "Registering Bedrock package with Windows...", 0, 1);
        let script = concat!(
            "$ErrorActionPreference = 'Stop'; ",
            "try { Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register $env:PF_MANIFEST } ",
            "catch { ",
            "  if ($_.Exception.Message -match '0x80073CFB|0x80073D06') { ",
            "    $dev = Get-AppxPackage -Name $env:PF_PKG -ErrorAction SilentlyContinue | Where-Object { $_.IsDevelopmentMode } | Select-Object -First 1; ",
            "    if ($dev) { ",
            "      $old = if ($dev.InstallLocation) { Join-Path $dev.InstallLocation 'AppxManifest.xml' } else { $null }; ",
            "      Remove-AppxPackage -Package $dev.PackageFullName -PreserveApplicationData -ErrorAction Stop; ",
            "      try { Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register $env:PF_MANIFEST } ",
            "      catch { if ($old -and (Test-Path -LiteralPath $old)) { Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Register $old -ErrorAction SilentlyContinue }; throw } ",
            "    } else { throw } ",
            "  } else { throw } ",
            "}"
        );
        let manifest_s = manifest.to_string_lossy().to_string();
        run_powershell_hidden(
            script,
            &[("PF_MANIFEST", &manifest_s), ("PF_PKG", &pkg_name)],
        )?;
        Ok(install_dir.to_string_lossy().to_string())
    } else if entry.is_gdk {
        if entry.download_urls.is_empty() {
            return Err("Selected GDK version has no download mirrors available.".to_string());
        }
        let msixvc_path = installers_dir.join(format!("{chan_seg} {ver_seg}.msixvc"));
        let mut last_err = String::new();
        let mut downloaded = false;
        for (idx, url) in entry.download_urls.iter().enumerate() {
            let label = format!(
                "Downloading Bedrock {} GDK (mirror {}/{})...",
                entry.version,
                idx + 1,
                entry.download_urls.len()
            );
            match download_with_progress(
                &client,
                url,
                &msixvc_path,
                ExpectedDigests {
                    sha1: None,
                    sha256: None,
                    md5_hex: Some(entry.md5.as_str()),
                },
                &label,
                cancel,
                |msg, cur, tot| on_progress("download", msg, cur, tot),
            )
            .await
            {
                Ok(()) => {
                    downloaded = true;
                    break;
                }
                Err(e) => {
                    if is_cancelled(cancel) {
                        let _ = tokio::fs::remove_file(&msixvc_path).await;
                        return Err(e);
                    }
                    last_err = e;
                }
            }
        }
        if !downloaded {
            return Err(format!(
                "All GDK download mirrors failed for Bedrock {}: {last_err}",
                entry.version
            ));
        }
        if is_cancelled(cancel) {
            let _ = tokio::fs::remove_file(&msixvc_path).await;
            return Err("Bedrock installation cancelled.".to_string());
        }
        on_progress("register", "Installing GDK package via Windows AppX...", 0, 1);
        let script = concat!(
            "$ErrorActionPreference = 'Stop'; ",
            "$existing = Get-AppxPackage -Name $env:PF_PKG -ErrorAction SilentlyContinue; ",
            "foreach ($pkg in @($existing)) { ",
            "  if ($pkg -and $pkg.IsDevelopmentMode) { Remove-AppxPackage -Package $pkg.PackageFullName -PreserveApplicationData -ErrorAction Stop } ",
            "} ",
            "Add-AppxPackage -ForceApplicationShutdown -ForceUpdateFromAnyVersion -Path $env:PF_MSIXVC"
        );
        let msixvc_s = msixvc_path.to_string_lossy().to_string();
        run_powershell_hidden(script, &[("PF_PKG", &pkg_name), ("PF_MSIXVC", &msixvc_s)])?;
        let _ = tokio::fs::remove_file(&msixvc_path).await;
        let d_clone = data_dir.to_path_buf();
        let scanned = tokio::task::spawn_blocking(move || scan_installed_packages(&d_clone))
            .await
            .unwrap_or_default();
        let loc = scanned
            .into_iter()
            .find(|p| p.package_family_name.eq_ignore_ascii_case(&entry.package_family_name))
            .map(|p| p.install_location)
            .unwrap_or_default();
        Ok(loc)
    } else {
        Err("Unsupported Bedrock package type.".to_string())
    }
}

#[cfg(not(windows))]
pub async fn install_bedrock_package<F>(
    data_dir: &Path,
    entry: &BedrockCatalogEntry,
    on_progress: F,
) -> Result<String, String>
where
    F: FnMut(&str, &str, u64, u64),
{
    install_bedrock_package_cancellable(data_dir, entry, None, on_progress).await
}

#[cfg(not(windows))]
pub async fn install_bedrock_package_cancellable<F>(
    _data_dir: &Path,
    entry: &BedrockCatalogEntry,
    cancel: Option<&AtomicBool>,
    _on_progress: F,
) -> Result<String, String>
where
    F: FnMut(&str, &str, u64, u64),
{
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err("Bedrock installation cancelled.".to_string());
    }
    Err(format!(
        "Selected {} ({}) is not installed. Automatic download/install requires Windows (Linux: install mcpelauncher-client or Flatpak io.mrarm.mcpelauncher; macOS: place a pre-extracted GDK folder in bedrock/versions with Wine/CrossOver).",
        entry.version, entry.channel
    ))
}

pub fn probe_bedrock_runtime() -> BedrockRuntimeStatus {
    #[cfg(windows)]
    {
        let packages = bedrock::scan_winrt_packages();
        let available = !packages.is_empty();
        let detail = if available {
            format!("Found {} installed Minecraft Bedrock package(s).", packages.len())
        } else {
            "No Microsoft.MinecraftUWP/WindowsBeta package detected. Install Bedrock from Microsoft Store or Xbox app.".to_string()
        };
        BedrockRuntimeStatus {
            os: "windows".to_string(),
            available,
            backend: "winrt-aumid".to_string(),
            detail,
            packages,
        }
    }

    #[cfg(target_os = "macos")]
    {
        let wine_path = find_in_path("wine64")
            .or_else(|| find_in_path("wine"))
            .or_else(|| {
                ["/Applications/CrossOver.app", "/Applications/Whisky.app"]
                    .iter()
                    .find(|p| Path::new(p).exists())
                    .map(|s| (*s).to_string())
            });
        let available = wine_path.is_some();
        let detail = match wine_path {
            Some(p) => format!("Detected compatibility layer: {p}"),
            None => "Install Wine/CrossOver/Whisky or mcpelauncher-mac to run Bedrock on macOS.".to_string(),
        };
        BedrockRuntimeStatus {
            os: "macos".to_string(),
            available,
            backend: "wine-metalsharp".to_string(),
            detail,
            packages: Vec::new(),
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(bin) = find_in_path("mcpelauncher-client") {
            return BedrockRuntimeStatus {
                os: "linux".to_string(),
                available: true,
                backend: "mcpelauncher-native".to_string(),
                detail: format!("Found {bin}"),
                packages: Vec::new(),
            };
        }
        let flatpak_ok = std::process::Command::new("flatpak")
            .args(["info", "io.mrarm.mcpelauncher"])
            .output()
            .is_ok_and(|o| o.status.success());
        if flatpak_ok {
            return BedrockRuntimeStatus {
                os: "linux".to_string(),
                available: true,
                backend: "mcpelauncher-flatpak".to_string(),
                detail: "Found Flatpak io.mrarm.mcpelauncher".to_string(),
                packages: Vec::new(),
            };
        }
        BedrockRuntimeStatus {
            os: "linux".to_string(),
            available: false,
            backend: "mcpelauncher".to_string(),
            detail: "Install mcpelauncher-client or Flatpak io.mrarm.mcpelauncher to launch Bedrock on Linux.".to_string(),
            packages: Vec::new(),
        }
    }
}

pub fn launch_bedrock(channel: &str, instance_dir: &Path) -> Result<String, String> {
    let meta = load_bedrock_instance_meta(instance_dir);
    let is_preview = meta
        .as_ref()
        .is_some_and(|m| m.channel.eq_ignore_ascii_case("preview") || m.package_family_name.eq_ignore_ascii_case(BEDROCK_PREVIEW_FAMILY))
        || channel.eq_ignore_ascii_case("preview");

    #[cfg(windows)]
    {
        let family = meta
            .as_ref()
            .map(|m| m.package_family_name.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(if is_preview {
                BEDROCK_PREVIEW_FAMILY
            } else {
                BEDROCK_RELEASE_FAMILY
            });
        let aumid = bedrock::query_aumid_by_family(family);
        if aumid.is_empty() {
            return Err(format!(
                "Could not find installed AUMID for {family}. Install Minecraft Bedrock first."
            ));
        }
        let pid = bedrock::activate_by_aumid(&aumid, "")?;
        Ok(format!("Launched {aumid} (PID {pid})."))
    }

    #[cfg(target_os = "linux")]
    {
        let _ = is_preview;
        if let Some(bin) = find_in_path("mcpelauncher-client") {
            std::process::Command::new(bin)
                .arg("-dg")
                .arg(instance_dir)
                .spawn()
                .map_err(|e| format!("Failed to spawn mcpelauncher-client: {e}"))?;
            return Ok("Launched mcpelauncher-client.".to_string());
        }
        let flatpak_ok = std::process::Command::new("flatpak")
            .args(["info", "io.mrarm.mcpelauncher"])
            .output()
            .is_ok_and(|o| o.status.success());
        if flatpak_ok {
            std::process::Command::new("flatpak")
                .args(["run", "io.mrarm.mcpelauncher", "-dg"])
                .arg(instance_dir)
                .spawn()
                .map_err(|e| format!("Failed to launch Flatpak mcpelauncher: {e}"))?;
            return Ok("Launched Flatpak io.mrarm.mcpelauncher.".to_string());
        }
        Err("mcpelauncher is not installed on this Linux system.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (is_preview, instance_dir);
        let status = probe_bedrock_runtime();
        if !status.available {
            return Err(status.detail);
        }
        Err(format!(
            "Detected {} — automated macOS Bedrock prefix setup requires configuring your GDK/Wine bundle path.",
            status.detail
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_probe_returns_current_os() {
        let s = probe_bedrock_runtime();
        assert!(!s.os.is_empty());
        assert!(!s.backend.is_empty());
    }

    #[test]
    fn embeds_uwp_catalog_and_merges_installed() {
        let uwp = bedrock::parse_uwp_catalog_json(EMBEDDED_UWP_VERSIONS);
        assert!(uwp.len() > 100);
        let installed = vec![BedrockCatalogEntry {
            version: "1.21.50.7".to_string(),
            channel: "Release".to_string(),
            package_family_name: BEDROCK_RELEASE_FAMILY.to_string(),
            is_installed: true,
            is_gdk: true,
            is_uwp: false,
            install_location: "C:\\XboxGames\\Minecraft\\Content".to_string(),
            package_full_name: String::new(),
            is_registered: false,
            is_development_mode: false,
            download_urls: Vec::new(),
            md5: String::new(),
            update_id: String::new(),
            timestamp: 0,
            recommended: false,
        }];
        let merged = merge_and_sort_catalog(installed, uwp);
        assert!(merged.iter().any(|e| e.is_installed && e.recommended));
        assert!(merged.iter().any(|e| e.version == "1.21.50.7" && e.is_installed));
    }

    #[test]
    fn decodes_base64_and_roundtrips_bedrock_meta() {
        assert_eq!(decode_base64("AQID"), Some(vec![1, 2, 3]));
        assert_eq!(decode_base64("AQI="), Some(vec![1, 2]));
        assert_eq!(decode_base64("!!!"), None);

        let dir = std::env::temp_dir().join(format!("prismfork_br_meta_{}", uuid::Uuid::new_v4()));
        let meta = BedrockInstanceMeta {
            package_family_name: BEDROCK_RELEASE_FAMILY.to_string(),
            channel: "Release".to_string(),
            version: "1.21.50".to_string(),
            is_uwp: false,
            is_gdk: true,
            install_location: "C:\\XboxGames\\Minecraft\\Content".to_string(),
        };
        save_bedrock_instance_meta(&dir, &meta).unwrap();
        let loaded = load_bedrock_instance_meta(&dir).unwrap();
        assert_eq!(loaded.package_family_name, BEDROCK_RELEASE_FAMILY);
        assert!(loaded.is_gdk);
        let _ = std::fs::remove_dir_all(&dir);
    }
}