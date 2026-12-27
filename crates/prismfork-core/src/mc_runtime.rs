// SPDX-License-Identifier: GPL-3.0-only
//! Mojang Java Edition runtime preparation, verified asset/library downloads,
//! safe native extraction, JVM argument assembly, and Adoptium JRE auto-download.

use crate::archive_path::is_safe_relative_archive_path;
use crate::java::DiscoveredJava;
use crate::launch::{build_quick_play_args, QuickPlayTarget};
use crate::meta::{fetch_mojang_versions, http_client, verify_sha1_hex};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::Sha1;
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

const MAX_CONCURRENT_DOWNLOADS: usize = 16;
const ASSETS_BASE_URL: &str = "https://resources.download.minecraft.net";
const ADOPTIUM_LATEST_URL: &str = "https://api.adoptium.net/v3/assets/latest";

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("Minecraft version '{0}' was not found in Mojang manifest")]
    VersionNotFound(String),
    #[error("Missing required metadata field: {0}")]
    MissingField(&'static str),
    #[error("No compatible Java runtime found (requires Java {0}+). Scan or auto-download Java in Settings → Java.")]
    MissingJava(u32),
    #[error("Checksum verification failed for {0}")]
    ChecksumMismatch(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("IO error: {0}")]
    Io(String),
    #[error("Archive error: {0}")]
    Archive(String),
    #[error("Unsupported platform for auto-download: {0}")]
    UnsupportedPlatform(String),
    #[error("Invalid path or argument: {0}")]
    InvalidPath(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgress {
    pub stage: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
}

#[derive(Clone)]
pub struct LaunchAuthContext {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: &'static str, // "msa" | "legacy"
}

impl std::fmt::Debug for LaunchAuthContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LaunchAuthContext")
            .field("username", &self.username)
            .field("uuid", &self.uuid)
            .field("access_token", &"[REDACTED]")
            .field("user_type", &self.user_type)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct PreparedJavaLaunch {
    pub java_path: PathBuf,
    pub working_dir: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    pub required_java_major: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OsConstraint {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionRule {
    pub action: String,
    pub os: Option<OsConstraint>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadArtifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryDownloads {
    pub artifact: Option<DownloadArtifact>,
    pub classifiers: Option<HashMap<String, DownloadArtifact>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExtractRules {
    pub exclude: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    pub natives: Option<HashMap<String, String>>,
    pub rules: Option<Vec<VersionRule>>,
    pub extract: Option<ExtractRules>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexMeta {
    pub id: String,
    pub sha1: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads {
    pub client: DownloadArtifact,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersionMeta {
    pub major_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionDetails {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: Option<String>,
    pub main_class: String,
    pub asset_index: AssetIndexMeta,
    pub assets: Option<String>,
    pub downloads: VersionDownloads,
    pub libraries: Vec<LibraryEntry>,
    pub arguments: Option<ArgumentsSection>,
    pub minecraft_arguments: Option<String>,
    pub java_version: Option<JavaVersionMeta>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArgumentsSection {
    pub game: Option<Vec<Value>>,
    pub jvm: Option<Vec<Value>>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetIndexDoc {
    objects: BTreeMap<String, AssetObject>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetObject {
    hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptiumPackage {
    pub url: String,
    pub sha256: String,
    pub filename: String,
}

/// Computes Mojang's exact offline player UUID (`UUID.nameUUIDFromBytes("OfflinePlayer:<name>")`).
pub fn offline_player_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(format!("OfflinePlayer:{username}").as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    hex::encode(bytes)
}

/// Parses a Java runtime version string into its major release number.
pub fn parse_java_major(raw: &str) -> Option<u32> {
    let mut parts = raw.trim().split(['.', '_', '-', '+']);
    let first = parts.next()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.next()?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}

/// Chooses the best installed Java runtime for `required_major`.
pub fn pick_java_for_major<'a>(
    installs: &'a [DiscoveredJava],
    required_major: u32,
) -> Option<&'a DiscoveredJava> {
    let mut candidates: Vec<(u32, &'a DiscoveredJava)> = installs
        .iter()
        .filter_map(|j| parse_java_major(&j.version).map(|m| (m, j)))
        .collect();

    if required_major <= 8
        && let Some((_, exact)) = candidates.iter().find(|(m, _)| *m == 8)
    {
        return Some(exact);
    }
    candidates.sort_by_key(|(m, _)| *m);
    candidates
        .into_iter()
        .find(|(m, _)| *m >= required_major)
        .map(|(_, j)| j)
}

fn current_mojang_os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn current_mojang_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        "x86" => "x86",
        other => other,
    }
}

fn arch_matches(rule_arch: &str, current_arch: &str) -> bool {
    let r = rule_arch.to_ascii_lowercase();
    let c = current_arch.to_ascii_lowercase();
    if r == c {
        return true;
    }
    matches!(
        (r.as_str(), c.as_str()),
        ("amd64" | "x64" | "x86_64", "amd64" | "x64" | "x86_64")
            | ("arm64" | "aarch64", "arm64" | "aarch64")
    )
}

/// Evaluates Mojang OS/arch/feature rules for a target platform.
pub fn rules_allow_os(rules: &[VersionRule], os_name: &str, arch: &str) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if let Some(features) = &rule.features
            && features.values().any(|&required| required)
        {
            continue;
        }
        let os_match = match &rule.os {
            None => true,
            Some(c) => {
                let name_ok = c
                    .name
                    .as_deref()
                    .is_none_or(|n| n.eq_ignore_ascii_case(os_name));
                let arch_ok = c
                    .arch
                    .as_deref()
                    .is_none_or(|a| arch_matches(a, arch));
                name_ok && arch_ok
            }
        };
        if os_match {
            allowed = rule.action.eq_ignore_ascii_case("allow");
        }
    }
    allowed
}

fn rules_allow_current_os(rules: Option<&[VersionRule]>) -> bool {
    match rules {
        None | Some([]) => true,
        Some(list) => rules_allow_os(list, current_mojang_os(), current_mojang_arch()),
    }
}

fn substitute_placeholders(input: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = input.to_string();
    for (k, v) in vars {
        let token = format!("${{{k}}}");
        if out.contains(&token) {
            out = out.replace(&token, v);
        }
    }
    out
}

fn expand_arg_values(
    items: &[Value],
    vars: &HashMap<&str, String>,
    os_name: &str,
    arch: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        if let Some(s) = item.as_str() {
            out.push(substitute_placeholders(s, vars));
            continue;
        }
        let Some(obj) = item.as_object() else {
            continue;
        };
        let rules: Vec<VersionRule> = obj
            .get("rules")
            .and_then(|r| serde_json::from_value(r.clone()).ok())
            .unwrap_or_default();
        if !rules_allow_os(&rules, os_name, arch) {
            continue;
        }
        match obj.get("value") {
            Some(Value::String(s)) => out.push(substitute_placeholders(s, vars)),
            Some(Value::Array(arr)) => {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        out.push(substitute_placeholders(s, vars));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn join_safe_relative(base: &Path, rel: &str) -> Result<PathBuf, RuntimeError> {
    if !is_safe_relative_archive_path(rel) {
        return Err(RuntimeError::InvalidPath(rel.to_string()));
    }
    let mut out = base.to_path_buf();
    for comp in rel.split('/') {
        out.push(comp);
    }
    Ok(out)
}

async fn file_matches_sha1(path: &Path, expected_hex: &str) -> bool {
    let bytes = match tokio::fs::read(path).await {
        Ok(b) => b,
        Err(_) => return false,
    };
    verify_sha1_hex(&bytes, expected_hex)
}

/// Downloads an HTTPS URL atomically to `dest`, verifying SHA-1 if provided.
pub async fn download_file_verified(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha1: Option<&str>,
) -> Result<(), RuntimeError> {
    download_file_verified_with_progress(client, url, dest, expected_sha1, None, |_, _| {}).await
}

pub async fn download_file_verified_with_progress<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha1: Option<&str>,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<(), RuntimeError>
where
    F: FnMut(u64, u64) + Send,
{
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(RuntimeError::InvalidPath("Aborted by user.".to_string()));
    }
    if !url.starts_with("https://") {
        return Err(RuntimeError::InvalidPath(format!("Refusing non-HTTPS URL: {url}")));
    }
    if let Some(sha1) = expected_sha1
        && file_matches_sha1(dest, sha1).await
    {
        if let Ok(meta) = tokio::fs::metadata(dest).await {
            on_progress(meta.len(), meta.len());
        }
        return Ok(());
    }
    if expected_sha1.is_none()
        && let Ok(meta) = tokio::fs::metadata(dest).await
    {
        on_progress(meta.len(), meta.len());
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))?;
    }

    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| RuntimeError::Http(e.to_string()))?;

    let total = resp.content_length().unwrap_or(0);
    on_progress(0, total);

    static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = dest
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    tmp_name.push(format!(".pf_tmp.{}.{seq}", std::process::id()));
    let tmp_path = dest.with_file_name(tmp_name);
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    let mut hasher = Sha1::new();
    let mut downloaded = 0u64;
    let mut last_report = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?
    {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(RuntimeError::InvalidPath("Aborted by user.".to_string()));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))?;
        downloaded += chunk.len() as u64;
        if downloaded.saturating_sub(last_report) >= 64 * 1024 || (total > 0 && downloaded >= total)
        {
            on_progress(downloaded, total);
            last_report = downloaded;
        }
    }
    on_progress(downloaded, total.max(downloaded));
    file.flush()
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    drop(file);

    if let Some(expected) = expected_sha1 {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(RuntimeError::ChecksumMismatch(
                dest.to_string_lossy().to_string(),
            ));
        }
    }

    tokio::fs::rename(&tmp_path, dest)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    Ok(())
}

fn dedup_lib_downloads(
    entries: Vec<(String, PathBuf, Option<String>)>,
) -> Vec<(String, PathBuf, Option<String>)> {
    let mut out: Vec<(String, PathBuf, Option<String>)> = Vec::with_capacity(entries.len());
    let mut seen: HashMap<PathBuf, usize> = HashMap::with_capacity(entries.len());
    for entry in entries {
        if let Some(&idx) = seen.get(&entry.1) {
            out[idx] = entry;
        } else {
            seen.insert(entry.1.clone(), out.len());
            out.push(entry);
        }
    }
    out
}

/// Safely extracts native library entries from a `.jar` into `natives_dir`.
pub fn extract_natives_jar(
    jar_path: &Path,
    natives_dir: &Path,
    excludes: &[String],
) -> Result<(), RuntimeError> {
    let file = std::fs::File::open(jar_path).map_err(|e| RuntimeError::Io(e.to_string()))?;
    extract_natives_reader(file, natives_dir, excludes)
}

fn extract_natives_reader<R: Read + std::io::Seek>(
    reader: R,
    natives_dir: &Path,
    excludes: &[String],
) -> Result<(), RuntimeError> {
    std::fs::create_dir_all(natives_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
    let canon_root =
        std::fs::canonicalize(natives_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;

    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| RuntimeError::Archive(e.to_string()))?;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| RuntimeError::Archive(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        if excludes.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        if !is_safe_relative_archive_path(&name) {
            continue;
        }
        let out_path = join_safe_relative(&canon_root, &name)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Io(e.to_string()))?;
            let canon_parent =
                std::fs::canonicalize(parent).map_err(|e| RuntimeError::Io(e.to_string()))?;
            if !canon_parent.starts_with(&canon_root) {
                return Err(RuntimeError::InvalidPath(name));
            }
        }
        let mut out_file =
            std::fs::File::create(&out_path).map_err(|e| RuntimeError::Io(e.to_string()))?;
        std::io::copy(&mut entry, &mut out_file).map_err(|e| RuntimeError::Io(e.to_string()))?;
    }
    Ok(())
}

/// Downloads and verifies Minecraft version metadata, client JAR, libraries,
/// natives, and assets, returning the complete JVM launch invocation.
#[allow(clippy::too_many_arguments)]
pub async fn prepare_java_launch<F>(
    meta_root: &Path,
    instance_dir: &Path,
    game_version: &str,
    loader: &str,
    loader_version: Option<&str>,
    memory_mb: i64,
    java_installs: &[DiscoveredJava],
    java_override: Option<&str>,
    auth: &LaunchAuthContext,
    quick_play: Option<&QuickPlayTarget>,
    mut on_progress: F,
) -> Result<PreparedJavaLaunch, RuntimeError>
where
    F: FnMut(LaunchProgress) + Send,
{
    let client = http_client().map_err(|e| RuntimeError::Http(e.to_string()))?;

    on_progress(LaunchProgress {
        stage: "meta".to_string(),
        message: format!("Fetching Mojang metadata for {game_version}..."),
        current: 0,
        total: 1,
    });

    let versions = fetch_mojang_versions(true)
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?;
    let summary = versions
        .into_iter()
        .find(|v| v.id == game_version)
        .ok_or_else(|| RuntimeError::VersionNotFound(game_version.to_string()))?;

    let versions_dir = meta_root.join("versions").join(&summary.id);
    let libraries_dir = meta_root.join("libraries");
    let assets_dir = meta_root.join("assets");
    let natives_dir = instance_dir.join("natives").join(&summary.id);
    let version_json_path = versions_dir.join(format!("{}.json", summary.id));

    download_file_verified(&client, &summary.url, &version_json_path, summary.sha1.as_deref())
        .await?;
    let json_bytes = tokio::fs::read(&version_json_path)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    let details: VersionDetails =
        serde_json::from_slice(&json_bytes).map_err(|e| RuntimeError::Archive(e.to_string()))?;

    let required_java_major = details.java_version.as_ref().map_or(8, |j| j.major_version);
    let java_path = if let Some(override_path) = java_override.filter(|s| !s.trim().is_empty()) {
        PathBuf::from(override_path)
    } else {
        let picked = pick_java_for_major(java_installs, required_java_major)
            .ok_or(RuntimeError::MissingJava(required_java_major))?;
        PathBuf::from(&picked.path)
    };

    on_progress(LaunchProgress {
        stage: "client".to_string(),
        message: format!("Verifying Minecraft {} client JAR...", details.id),
        current: 0,
        total: 1,
    });
    let client_jar_path = versions_dir.join(format!("{}.jar", details.id));
    download_file_verified(
        &client,
        &details.downloads.client.url,
        &client_jar_path,
        details.downloads.client.sha1.as_deref(),
    )
    .await?;

    // Collect rule-matched library JARs and legacy native classifiers.
    let mut classpath_entries: Vec<PathBuf> = Vec::new();
    let mut lib_downloads: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    let mut native_jars: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let os_key = current_mojang_os();
    let bitness = if cfg!(target_pointer_width = "64") { "64" } else { "32" };

    for lib in &details.libraries {
        if !rules_allow_current_os(lib.rules.as_deref()) {
            continue;
        }
        let Some(dl) = &lib.downloads else {
            continue;
        };
        if let Some(art) = &dl.artifact
            && let Some(rel) = &art.path
        {
            let target = join_safe_relative(&libraries_dir, rel)?;
            classpath_entries.push(target.clone());
            lib_downloads.push((art.url.clone(), target, art.sha1.clone()));
        }
        if let Some(natives_map) = &lib.natives
            && let Some(raw_classifier) = natives_map.get(os_key)
            && let Some(classifiers) = &dl.classifiers
        {
            let classifier = raw_classifier.replace("${arch}", bitness);
            if let Some(native_art) = classifiers.get(&classifier)
                && let Some(rel) = &native_art.path
            {
                let target = join_safe_relative(&libraries_dir, rel)?;
                let excludes = lib
                    .extract
                    .as_ref()
                    .and_then(|e| e.exclude.clone())
                    .unwrap_or_default();
                lib_downloads.push((native_art.url.clone(), target.clone(), native_art.sha1.clone()));
                native_jars.push((target, excludes));
            }
        }
    }

    // Resolve optional Fabric / Quilt / NeoForge / Forge loader profile and prepend its libraries.
    // Note: For modern 1.13+ Forge/NeoForge, this loads `version.json` from the official
    // installer JAR; `install_profile.json` patch processors are not executed here.
    let mut loader_main_class: Option<String> = None;
    let mut loader_jvm_vals: Vec<Value> = Vec::new();
    let mut loader_game_vals: Vec<Value> = Vec::new();
    let mut loader_classpath: Vec<PathBuf> = Vec::new();
    let loader_norm = loader.trim().to_ascii_lowercase();
    if matches!(
        loader_norm.as_str(),
        "fabric" | "quilt" | "neoforge" | "forge"
    ) {
        on_progress(LaunchProgress {
            stage: "loader".to_string(),
            message: format!("Resolving {loader_norm} loader for {game_version}..."),
            current: 0,
            total: 1,
        });
        let resolved_ver = match loader_version.map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => v.to_string(),
            None => {
                let list = crate::loaders::fetch_loader_versions(&loader_norm, game_version)
                    .await
                    .map_err(|e| RuntimeError::Http(e.to_string()))?;
                list.iter()
                    .find(|v| v.stable)
                    .or_else(|| list.first())
                    .map(|v| v.version.clone())
                    .ok_or_else(|| RuntimeError::VersionNotFound(format!("{loader_norm} for {game_version}")))?
            }
        };
        let cache_path = meta_root
            .join("versions")
            .join(format!("{}-{loader_norm}-{resolved_ver}.json", summary.id));
        let profile = if let Ok(cached) = tokio::fs::read(&cache_path).await
            && let Ok(parsed) = serde_json::from_slice::<crate::loaders::LoaderProfile>(&cached)
        {
            parsed
        } else {
            let fetched =
                crate::loaders::fetch_loader_profile(&loader_norm, game_version, &resolved_ver)
                    .await
                    .map_err(|e| RuntimeError::Http(e.to_string()))?;
            if let Some(parent) = cache_path.parent() {
                let _ = tokio::fs::create_dir_all(parent).await;
            }
            if let Ok(json) = serde_json::to_vec(&fetched) {
                let _ = tokio::fs::write(&cache_path, json).await;
            }
            fetched
        };
        loader_main_class = Some(profile.main_class);
        if let Some(args) = profile.arguments {
            loader_jvm_vals = args.jvm;
            loader_game_vals = args.game;
        }
        for lib in &profile.libraries {
            let (url, rel) = crate::loaders::loader_library_url(&loader_norm, lib)
                .map_err(|e| RuntimeError::InvalidPath(e.to_string()))?;
            let target = join_safe_relative(&libraries_dir, &rel)?;
            loader_classpath.push(target.clone());
            lib_downloads.push((url, target, lib.sha1.clone()));
        }
    }

    let lib_downloads = dedup_lib_downloads(lib_downloads);
    let total_libs = lib_downloads.len();
    on_progress(LaunchProgress {
        stage: "libraries".to_string(),
        message: format!("Downloading libraries ({total_libs})..."),
        current: 0,
        total: total_libs,
    });
    download_batch(&client, lib_downloads, "libraries", &mut on_progress).await?;

    for (jar, excludes) in native_jars {
        let natives_clone = natives_dir.clone();
        tokio::task::spawn_blocking(move || extract_natives_jar(&jar, &natives_clone, &excludes))
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))??;
    }

    // Download asset index and objects.
    let asset_index_id = details.asset_index.id.clone();
    let asset_index_path = assets_dir
        .join("indexes")
        .join(format!("{asset_index_id}.json"));
    download_file_verified(
        &client,
        &details.asset_index.url,
        &asset_index_path,
        details.asset_index.sha1.as_deref(),
    )
    .await?;

    let index_bytes = tokio::fs::read(&asset_index_path)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    let index_doc: AssetIndexDoc =
        serde_json::from_slice(&index_bytes).map_err(|e| RuntimeError::Archive(e.to_string()))?;

    let mut seen_hashes = std::collections::HashSet::new();
    let mut asset_downloads: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    for obj in index_doc.objects.values() {
        if obj.hash.len() < 2 || !seen_hashes.insert(obj.hash.clone()) {
            continue;
        }
        let prefix = &obj.hash[..2];
        let rel = format!("objects/{prefix}/{}", obj.hash);
        let dest = join_safe_relative(&assets_dir, &rel)?;
        let url = format!("{ASSETS_BASE_URL}/{prefix}/{}", obj.hash);
        asset_downloads.push((url, dest, Some(obj.hash.clone())));
    }
    let total_assets = asset_downloads.len();
    on_progress(LaunchProgress {
        stage: "assets".to_string(),
        message: format!("Verifying assets ({total_assets})..."),
        current: 0,
        total: total_assets,
    });
    download_batch(&client, asset_downloads, "assets", &mut on_progress).await?;

    // Assemble classpath (loader libraries first so patched dependencies win) and launch arguments.
    let mut final_cp = loader_classpath;
    final_cp.extend(classpath_entries);
    final_cp.push(client_jar_path);
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = final_cp
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(sep);

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", auth.username.clone());
    vars.insert("version_name", details.id.clone());
    vars.insert("game_directory", instance_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert(
        "assets_index_name",
        details.assets.clone().unwrap_or(asset_index_id),
    );
    vars.insert("auth_uuid", auth.uuid.clone());
    vars.insert("auth_access_token", auth.access_token.clone());
    vars.insert("auth_xuid", "0".to_string());
    vars.insert("clientid", "0".to_string());
    vars.insert("resolution_width", "854".to_string());
    vars.insert("resolution_height", "480".to_string());
    vars.insert("user_type", auth.user_type.to_string());
    vars.insert(
        "version_type",
        details
            .version_type
            .clone()
            .unwrap_or_else(|| "release".to_string()),
    );
    vars.insert("user_properties", "{}".to_string());
    vars.insert("natives_directory", natives_dir.to_string_lossy().to_string());
    vars.insert("launcher_name", "PrismFork".to_string());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").to_string());
    vars.insert("classpath", classpath.clone());
    vars.insert("classpath_separator", sep.to_string());
    vars.insert("library_directory", libraries_dir.to_string_lossy().to_string());
    vars.insert("game_assets", assets_dir.to_string_lossy().to_string());

    let mut jvm_args = vec![format!("-Xmx{}m", memory_mb.clamp(512, 65536))];
    let mut game_args = Vec::new();
    let arch_key = current_mojang_arch();

    if let Some(args) = &details.arguments {
        if let Some(jvm) = &args.jvm {
            jvm_args.extend(expand_arg_values(jvm, &vars, os_key, arch_key));
        } else {
            jvm_args.push(format!("-Djava.library.path={}", natives_dir.to_string_lossy()));
            jvm_args.push("-cp".to_string());
            jvm_args.push(classpath);
        }
        if let Some(game) = &args.game {
            game_args.extend(expand_arg_values(game, &vars, os_key, arch_key));
        }
    } else if let Some(legacy) = &details.minecraft_arguments {
        jvm_args.push(format!("-Djava.library.path={}", natives_dir.to_string_lossy()));
        jvm_args.push("-cp".to_string());
        jvm_args.push(classpath);
        for tok in legacy.split_whitespace() {
            game_args.push(substitute_placeholders(tok, &vars));
        }
    } else {
        return Err(RuntimeError::MissingField("arguments or minecraftArguments"));
    }

    merge_loader_launch_args(
        &mut jvm_args,
        &mut game_args,
        &loader_jvm_vals,
        &loader_game_vals,
        &vars,
        os_key,
        arch_key,
    );

    if let Some(qp) = quick_play {
        game_args.extend(build_quick_play_args(qp));
    }

    Ok(PreparedJavaLaunch {
        java_path,
        working_dir: instance_dir.to_path_buf(),
        jvm_args,
        main_class: loader_main_class.unwrap_or(details.main_class),
        game_args,
        required_java_major,
    })
}

/// Expands and appends loader JVM and game arguments into the prepared launch vectors.
fn merge_loader_launch_args(
    jvm_args: &mut Vec<String>,
    game_args: &mut Vec<String>,
    loader_jvm_vals: &[Value],
    loader_game_vals: &[Value],
    vars: &HashMap<&str, String>,
    os_name: &str,
    arch: &str,
) {
    if !loader_jvm_vals.is_empty() {
        jvm_args.extend(expand_arg_values(loader_jvm_vals, vars, os_name, arch));
    }
    if !loader_game_vals.is_empty() {
        game_args.extend(expand_arg_values(loader_game_vals, vars, os_name, arch));
    }
}

async fn download_batch<F>(
    client: &reqwest::Client,
    items: Vec<(String, PathBuf, Option<String>)>,
    stage: &str,
    on_progress: &mut F,
) -> Result<(), RuntimeError>
where
    F: FnMut(LaunchProgress) + Send,
{
    let total = items.len();
    if total == 0 {
        return Ok(());
    }
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS));
    let done = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(total);

    for (url, dest, sha1) in items {
        let permit = sem
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))?;
        let client = client.clone();
        let done_c = done.clone();
        handles.push(tokio::spawn(async move {
            let res = download_file_verified(&client, &url, &dest, sha1.as_deref()).await;
            let count = done_c.fetch_add(1, Ordering::Relaxed) + 1;
            drop(permit);
            res.map(|()| count)
        }));
    }

    let mut last_reported = 0usize;
    for handle in handles {
        let count = handle
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))??;
        if count == total || count.saturating_sub(last_reported) >= 10 {
            last_reported = count;
            on_progress(LaunchProgress {
                stage: stage.to_string(),
                message: format!("Downloaded {count}/{total} {stage}..."),
                current: count,
                total,
            });
        }
    }
    Ok(())
}

/// Parses the Adoptium v3 latest assets JSON response into a package descriptor.
pub fn parse_adoptium_package(bytes: &[u8]) -> Option<AdoptiumPackage> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    let pkg = doc
        .as_array()?
        .first()?
        .get("binary")?
        .get("package")?;
    let url = pkg.get("link")?.as_str()?.to_string();
    let sha256 = pkg.get("checksum")?.as_str()?.to_string();
    let filename = pkg.get("name")?.as_str()?.to_string();
    if !url.starts_with("https://") || sha256.is_empty() || filename.is_empty() {
        return None;
    }
    Some(AdoptiumPackage {
        url,
        sha256,
        filename,
    })
}

fn find_java_binary(root: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let exe = if cfg!(windows) { "java.exe" } else { "java" };
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path.file_name().and_then(|n| n.to_str()) == Some(exe)
            && path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("bin")
        {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = find_java_binary(&path, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

fn extract_java_archive(archive_path: &Path, dest_dir: &Path) -> Result<PathBuf, RuntimeError> {
    let name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    std::fs::create_dir_all(dest_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
    if name.ends_with(".zip") {
        let file = std::fs::File::open(archive_path).map_err(|e| RuntimeError::Io(e.to_string()))?;
        extract_natives_reader(file, dest_dir, &[])?;
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let file = std::fs::File::open(archive_path).map_err(|e| RuntimeError::Io(e.to_string()))?;
        let gz = flate2::read::GzDecoder::new(file);
        let mut tar_archive = tar::Archive::new(gz);
        let canon_root =
            std::fs::canonicalize(dest_dir).map_err(|e| RuntimeError::Io(e.to_string()))?;
        for entry in tar_archive
            .entries()
            .map_err(|e| RuntimeError::Archive(e.to_string()))?
        {
            let mut entry = entry.map_err(|e| RuntimeError::Archive(e.to_string()))?;
            let path = entry
                .path()
                .map_err(|e| RuntimeError::Archive(e.to_string()))?;
            let rel = path.to_string_lossy().replace('\\', "/");
            let trimmed = rel.trim_start_matches("./");
            if trimmed.is_empty() || !is_safe_relative_archive_path(trimmed) {
                continue;
            }
            let entry_type = entry.header().entry_type();
            if !(entry_type.is_file() || entry_type.is_dir()) {
                continue;
            }
            let target = join_safe_relative(&canon_root, trimmed)?;
            if entry_type.is_dir() {
                std::fs::create_dir_all(&target).map_err(|e| RuntimeError::Io(e.to_string()))?;
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Io(e.to_string()))?;
                }
                entry
                    .unpack(&target)
                    .map_err(|e| RuntimeError::Archive(e.to_string()))?;
            }
        }
    } else {
        return Err(RuntimeError::Archive(format!(
            "Unsupported JRE archive format: {name}"
        )));
    }

    find_java_binary(dest_dir, 6)
        .ok_or_else(|| RuntimeError::Archive("Extracted JRE missing bin/java executable".to_string()))
}

/// Downloads and verifies an Adoptium Temurin JRE for `major` (8, 17, 21).
pub async fn download_temurin_java(
    major: u32,
    runtime_root: &Path,
) -> Result<PathBuf, RuntimeError> {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        other => return Err(RuntimeError::UnsupportedPlatform(other.to_string())),
    };

    let client = http_client().map_err(|e| RuntimeError::Http(e.to_string()))?;
    let meta_url = format!(
        "{ADOPTIUM_LATEST_URL}/{major}/hotspot?os={os}&architecture={arch}&image_type=jre"
    );
    let meta_bytes = client
        .get(meta_url)
        .send()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| RuntimeError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?;

    let pkg = parse_adoptium_package(&meta_bytes)
        .ok_or(RuntimeError::MissingField("Adoptium JRE package metadata"))?;

    let target_dir = runtime_root.join(format!("jre-{major}"));
    let archive_path = runtime_root.join(format!("jre-{major}-{}", pkg.filename));
    tokio::fs::create_dir_all(runtime_root)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;

    let mut resp = client
        .get(&pkg.url)
        .send()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| RuntimeError::Http(e.to_string()))?;

    let mut file = tokio::fs::File::create(&archive_path)
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    let mut hasher = Sha256::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| RuntimeError::Http(e.to_string()))?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| RuntimeError::Io(e.to_string()))?;
    }
    file.flush()
        .await
        .map_err(|e| RuntimeError::Io(e.to_string()))?;
    drop(file);

    let actual_sha256 = hex::encode(hasher.finalize());
    if !actual_sha256.eq_ignore_ascii_case(pkg.sha256.trim()) {
        let _ = tokio::fs::remove_file(&archive_path).await;
        return Err(RuntimeError::ChecksumMismatch(pkg.filename));
    }

    let archive_clone = archive_path.clone();
    let dest_clone = target_dir.clone();
    let java_bin = tokio::task::spawn_blocking(move || {
        extract_java_archive(&archive_clone, &dest_clone)
    })
    .await
    .map_err(|e| RuntimeError::Io(e.to_string()))??;
    let _ = tokio::fs::remove_file(&archive_path).await;
    Ok(java_bin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn computes_exact_offline_player_uuid() {
        assert_eq!(
            offline_player_uuid("Steve"),
            "5627dd98e6be3c21b8a8e92344183641"
        );
    }

    #[test]
    fn parses_java_major_versions() {
        assert_eq!(parse_java_major("1.8.0_422"), Some(8));
        assert_eq!(parse_java_major("17.0.12"), Some(17));
        assert_eq!(parse_java_major("21.0.4+7"), Some(21));
        assert_eq!(parse_java_major("25.0.5.1"), Some(25));
    }

    #[test]
    fn picks_best_matching_java() {
        let installs = vec![
            DiscoveredJava {
                path: "j21".to_string(),
                version: "21.0.4".to_string(),
                arch: "64-bit".to_string(),
            },
            DiscoveredJava {
                path: "j8".to_string(),
                version: "1.8.0_402".to_string(),
                arch: "64-bit".to_string(),
            },
        ];
        assert_eq!(pick_java_for_major(&installs, 8).unwrap().path, "j8");
        assert_eq!(pick_java_for_major(&installs, 17).unwrap().path, "j21");
        assert!(pick_java_for_major(&installs, 25).is_none());
    }

    #[test]
    fn evaluates_mojang_rules() {
        let rules = vec![
            VersionRule {
                action: "allow".to_string(),
                os: Some(OsConstraint {
                    name: Some("windows".to_string()),
                    arch: Some("x64".to_string()),
                }),
                features: None,
            },
            VersionRule {
                action: "disallow".to_string(),
                os: None,
                features: Some(HashMap::from([("is_demo_user".to_string(), true)])),
            },
        ];
        assert!(rules_allow_os(&rules, "windows", "x86_64"));
        assert!(!rules_allow_os(&rules, "linux", "x86_64"));
    }

    #[test]
    fn extracts_safe_natives_and_blocks_traversal() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("META-INF/MANIFEST.MF", opts).unwrap();
            zw.write_all(b"skip").unwrap();
            zw.start_file("../escape.dll", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.start_file("lwjgl.dll", opts).unwrap();
            zw.write_all(b"ok").unwrap();
            zw.finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("prismfork_nat_{}", uuid::Uuid::new_v4()));
        buf.set_position(0);
        extract_natives_reader(buf, &dir, &["META-INF/".to_string()]).unwrap();
        assert!(dir.join("lwjgl.dll").is_file());
        assert!(!dir.join("META-INF/MANIFEST.MF").exists());
        assert!(!dir.parent().unwrap().join("escape.dll").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn merges_neoforge_and_forge_loader_arguments() {
        let mut jvm_args = vec!["-Xmx4096m".to_string()];
        let mut game_args = vec!["--username".to_string(), "Steve".to_string()];
        let loader_jvm = vec![serde_json::json!("-DlibraryDirectory=${library_directory}")];
        let loader_game = vec![
            serde_json::json!("--fml.neoForgeVersion"),
            serde_json::json!("21.1.72"),
            serde_json::json!({
                "rules": [{"action": "allow", "os": {"name": "windows"}}],
                "value": "--win-only"
            }),
        ];
        let mut vars = HashMap::new();
        vars.insert("library_directory", "/meta/libraries".to_string());

        merge_loader_launch_args(
            &mut jvm_args,
            &mut game_args,
            &loader_jvm,
            &loader_game,
            &vars,
            "windows",
            "x86_64",
        );

        assert_eq!(jvm_args[1], "-DlibraryDirectory=/meta/libraries");
        assert!(game_args.contains(&"--fml.neoForgeVersion".to_string()));
        assert!(game_args.contains(&"21.1.72".to_string()));
        assert!(game_args.contains(&"--win-only".to_string()));
    }

    #[test]
    fn parses_adoptium_package_metadata() {
        let raw = br#"[{
            "binary": {
                "package": {
                    "link": "https://github.com/adoptium/jre21.zip",
                    "checksum": "deadbeef",
                    "name": "jre21.zip"
                }
            }
        }]"#;
        let pkg = parse_adoptium_package(raw).unwrap();
        assert_eq!(pkg.filename, "jre21.zip");
        assert_eq!(pkg.sha256, "deadbeef");
    }

    #[test]
    fn deduplicates_lib_downloads_preferring_later_loader_entry() {
        let shared = PathBuf::from("/meta/libraries/org/ow2/asm/asm-9.6.jar");
        let unique = PathBuf::from("/meta/libraries/com/mojang/authlib.jar");
        let deduped = dedup_lib_downloads(vec![
            (
                "https://libraries.minecraft.net/asm-9.6.jar".to_string(),
                shared.clone(),
                Some("vanilla-sha".to_string()),
            ),
            (
                "https://libraries.minecraft.net/authlib.jar".to_string(),
                unique.clone(),
                Some("auth-sha".to_string()),
            ),
            (
                "https://maven.fabricmc.net/asm-9.6.jar".to_string(),
                shared.clone(),
                Some("loader-sha".to_string()),
            ),
        ]);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].1, shared);
        assert_eq!(deduped[0].0, "https://maven.fabricmc.net/asm-9.6.jar");
        assert_eq!(deduped[0].2.as_deref(), Some("loader-sha"));
        assert_eq!(deduped[1].1, unique);
    }
}
