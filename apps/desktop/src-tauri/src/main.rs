// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use prismfork_core::{
    auth_msa::{self, DevicePollResult},
    bedrock_runtime::{
        self, BedrockCatalogEntry, BedrockInstanceMeta, BedrockRuntimeStatus,
    },
    coop,
    curseforge::{
        self, CurseForgeCategory, CurseForgeFileEntry, CurseForgeFingerprintMatch,
        CurseForgeModHit,
    },
    db::{self, AccountRecord, InstanceRecord, JavaInstallRecord, PlaytimeStats},
    instance_ops::{self, ContentItem, CustomIconEntry},
    java::{self, DiscoveredJava},
    launch::{self, QuickPlayTarget},
    loaders::{self, LoaderVersionEntry},
    logs,
    mc_runtime::{self, LaunchAuthContext},
    meta::{self, MojangVersionSummary},
    mod_bisect::ModBisectState,
    modpacks,
    modrinth::{
        self, ModUpdateCandidate, ModrinthCategoryTag, ModrinthProjectDetails,
        ModrinthProjectHit, ModrinthSearchFilters, ModrinthVersion,
    },
    news::{self, NewsEntry},
    play_hub::{self, DiscoveredWorld, PlayHubSnapshot},
    secrets,
    server_jar,
    server_ping::{self, ServerPingResult},
    server_props,
    servers::{self, LocalServerRecord, ServerBackupItem},
    skins::{self, CapeEntry},
    thirdparty_packs::{self, ExternalPackHit},
    updater::{self, ParsedReleaseInfo},
    LauncherInfo,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, State};
use tokio::sync::{oneshot, Mutex};

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

struct PendingMsaLogin {
    client_id: String,
    device_code: String,
    interval_secs: u64,
    expires_at_unix: i64,
}

struct RunningServerHandle {
    cmd_tx: tokio::sync::mpsc::Sender<String>,
    stop_tx: Option<oneshot::Sender<()>>,
    kill_tx: Option<oneshot::Sender<()>>,
}

struct AppState {
    pool: SqlitePool,
    data_dir: PathBuf,
    instances_root: PathBuf,
    servers_root: PathBuf,
    meta_root: PathBuf,
    java_root: PathBuf,
    pending_msa: Mutex<Option<PendingMsaLogin>>,
    running_games: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    running_servers: Arc<Mutex<HashMap<String, RunningServerHandle>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerLogEvent {
    server_id: String,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerStateEvent {
    server_id: String,
    status: &'static str, // "running" | "stopped" | "crashed"
    message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CoopStatusView {
    e4mc_installed: bool,
    link: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstanceServerEntry {
    name: String,
    ip: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyModUpdateItem {
    old_file_name: String,
    version_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInstancePayload {
    id: String,
    name: String,
    game_version: String,
    loader: String,
    loader_version: Option<String>,
    java_path: Option<String>,
    memory_mb: i64,
    group_name: String,
    notes: String,
    icon_key: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportResult {
    path: String,
    file_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchInstancePayload {
    instance_id: String,
    account_id: Option<String>,
    quick_play: Option<QuickPlayTarget>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProgressEvent {
    instance_id: String,
    stage: String,
    message: String,
    current: usize,
    total: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchLogEvent {
    instance_id: String,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchStateEvent {
    instance_id: String,
    status: &'static str, // "preparing" | "running" | "stopped" | "crashed"
    exit_code: Option<i32>,
    crash_diagnosis: Option<String>,
    message: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MsaClientIdStatus {
    configured: bool,
    source: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MsaDeviceStartView {
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MsaPollView {
    status: &'static str,
    interval_secs: u64,
    account: Option<AccountRecord>,
    message: Option<String>,
}

fn is_valid_setting_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-')
}

#[tauri::command]
fn get_launcher_info() -> LauncherInfo {
    LauncherInfo::current()
}

#[tauri::command]
async fn list_instances(state: State<'_, AppState>) -> Result<Vec<InstanceRecord>, String> {
    db::list_instances(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateInstancePayload {
    name: String,
    edition: String,
    game_version: String,
    loader: String,
    loader_version: Option<String>,
    memory_mb: i64,
    group_name: Option<String>,
    icon_key: Option<String>,
}

#[tauri::command]
async fn create_instance(
    state: State<'_, AppState>,
    payload: CreateInstancePayload,
) -> Result<InstanceRecord, String> {
    if payload.name.trim().is_empty() {
        return Err("Instance name cannot be empty".to_string());
    }
    if payload.edition != "java" && payload.edition != "bedrock" {
        return Err("Invalid edition".to_string());
    }
    db::create_instance_with_dir(
        &state.pool,
        &state.instances_root,
        db::NewInstanceParams {
            name: &payload.name,
            edition: &payload.edition,
            game_version: &payload.game_version,
            loader: &payload.loader,
            loader_version: payload.loader_version.as_deref(),
            memory_mb: payload.memory_mb,
            group_name: payload.group_name.as_deref().unwrap_or(""),
            icon_key: payload.icon_key.as_deref(),
        },
    )
    .await
}

async fn require_instance_dir(state: &State<'_, AppState>, id: &str) -> Result<(InstanceRecord, PathBuf), String> {
    let inst = db::get_instance(&state.pool, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Instance not found.")?;
    let dir = match inst.instance_dir {
        Some(ref d) => PathBuf::from(d),
        None => db::ensure_instance_dir(&state.instances_root, &inst.id, &inst.name).await?,
    };
    Ok((inst, dir))
}

#[tauri::command]
async fn fetch_loader_versions(
    loader: String,
    mc_version: String,
) -> Result<Vec<LoaderVersionEntry>, String> {
    loaders::fetch_loader_versions(&loader, &mc_version)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_instance(
    state: State<'_, AppState>,
    payload: UpdateInstancePayload,
) -> Result<InstanceRecord, String> {
    db::update_instance(
        &state.pool,
        db::InstanceUpdateParams {
            id: &payload.id,
            name: &payload.name,
            game_version: &payload.game_version,
            loader: &payload.loader,
            loader_version: payload.loader_version.as_deref(),
            java_path: payload.java_path.as_deref(),
            memory_mb: payload.memory_mb,
            group_name: &payload.group_name,
            notes: &payload.notes,
            icon_key: payload.icon_key.as_deref(),
        },
    )
    .await?
    .ok_or_else(|| "Instance not found.".to_string())
}

#[tauri::command]
async fn set_instance_group(
    state: State<'_, AppState>,
    id: String,
    group_name: String,
) -> Result<InstanceRecord, String> {
    db::set_instance_group(&state.pool, &id, &group_name)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Instance not found.".to_string())
}

#[tauri::command]
async fn copy_instance(
    state: State<'_, AppState>,
    id: String,
    new_name: String,
) -> Result<InstanceRecord, String> {
    if new_name.trim().is_empty() {
        return Err("New instance name cannot be empty.".to_string());
    }
    let (src, src_dir) = require_instance_dir(&state, &id).await?;
    let new_id = format!("{:x}", now_unix_secs()) + "-" + &src.id.chars().take(8).collect::<String>();
    let dst_dir = instance_ops::copy_instance_dir(&src_dir, &state.instances_root, &new_id, &new_name).await?;
    db::insert_copied_instance(&state.pool, &src, &new_id, &new_name, &dst_dir)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_instance(state: State<'_, AppState>, id: String) -> Result<ExportResult, String> {
    let (inst, dir) = require_instance_dir(&state, &id).await?;
    let slug = db::safe_instance_slug(&inst.name);
    let file_name = format!("{slug}.zip");
    let out_path = state.data_dir.join("exports").join(&file_name);
    let out_clone = out_path.clone();
    tokio::task::spawn_blocking(move || instance_ops::export_instance_zip(&dir, &out_clone))
        .await
        .map_err(|e| e.to_string())??;
    Ok(ExportResult {
        path: out_path.to_string_lossy().to_string(),
        file_name,
    })
}

#[tauri::command]
async fn open_instance_folder(
    state: State<'_, AppState>,
    id: String,
    subfolder: Option<String>,
) -> Result<(), String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    let target = match subfolder.as_deref() {
        Some(sub) if matches!(sub, "mods" | "config" | "saves" | "screenshots" | "logs" | "resourcepacks" | "shaderpacks" | "datapacks") => {
            let p = dir.join(sub);
            let _ = std::fs::create_dir_all(&p);
            p
        }
        Some(other) => return Err(format!("Unsupported subfolder: {other}")),
        None => dir,
    };
    instance_ops::open_folder_native(&target)
}

#[tauri::command]
async fn create_instance_shortcut(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let (inst, _dir) = require_instance_dir(&state, &id).await?;
    let desktop = dirs::desktop_dir().ok_or("Could not locate Desktop directory.")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = instance_ops::create_desktop_shortcut(&desktop, &inst.id, &inst.name, &exe)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn pick_local_file(filter_ext: String) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || instance_ops::pick_local_file_native(&filter_ext))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn add_instance_content_file(
    state: State<'_, AppState>,
    id: String,
    category: String,
    src_path: String,
) -> Result<String, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || {
        instance_ops::copy_local_content_file(&dir, &category, std::path::Path::new(&src_path))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn check_instance_mod_updates(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ModUpdateCandidate>, String> {
    let (inst, dir) = require_instance_dir(&state, &id).await?;
    modrinth::check_mod_updates(&dir, &inst.loader, &inst.game_version)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_instance_mod_updates(
    state: State<'_, AppState>,
    id: String,
    updates: Vec<ApplyModUpdateItem>,
) -> Result<Vec<String>, String> {
    if updates.is_empty() {
        return Ok(Vec::new());
    }
    let (inst, dir) = require_instance_dir(&state, &id).await?;
    let snap_dir = dir.clone();
    tokio::task::spawn_blocking(move || instance_ops::snapshot_mods_for_rollback(&snap_dir))
        .await
        .map_err(|e| e.to_string())??;

    let mut installed_all = Vec::new();
    for item in updates {
        let installed = modrinth::install_version_into_instance(
            &dir,
            "mods",
            &item.version_id,
            Some(inst.loader.as_str()),
            Some(inst.game_version.as_str()),
            false,
        )
        .await
        .map_err(|e| e.to_string())?;
        let new_primary = installed.first().cloned().unwrap_or_default();
        if !new_primary.is_empty() && new_primary != item.old_file_name {
            let del_dir = dir.clone();
            let old_name = item.old_file_name;
            let _ = tokio::task::spawn_blocking(move || {
                instance_ops::delete_content_item(&del_dir, "mods", &old_name)
            })
            .await;
        }
        installed_all.extend(installed);
    }
    Ok(installed_all)
}

#[tauri::command]
async fn has_instance_mods_rollback(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    Ok(instance_ops::has_mods_rollback(&dir))
}

#[tauri::command]
async fn restore_instance_mods_rollback(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::restore_mods_rollback(&dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_instance_servers(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<InstanceServerEntry>, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    let path = dir.join("servers.dat");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
    Ok(play_hub::parse_servers_dat(&bytes)
        .into_iter()
        .map(|(name, ip)| InstanceServerEntry { name, ip })
        .collect())
}

#[tauri::command]
async fn save_instance_servers(
    state: State<'_, AppState>,
    id: String,
    entries: Vec<InstanceServerEntry>,
) -> Result<(), String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    let path = dir.join("servers.dat");
    let pairs: Vec<(String, String)> = entries
        .into_iter()
        .filter(|e| !e.ip.trim().is_empty())
        .map(|e| {
            let ip = e.ip.trim().to_string();
            let name = if e.name.trim().is_empty() {
                ip.clone()
            } else {
                e.name.trim().to_string()
            };
            (name, ip)
        })
        .collect();
    tokio::task::spawn_blocking(move || play_hub::write_servers_dat(&path, &pairs))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_instance_content(
    state: State<'_, AppState>,
    id: String,
    category: String,
) -> Result<Vec<ContentItem>, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::list_content_items(&dir, &category))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn toggle_instance_content(
    state: State<'_, AppState>,
    id: String,
    category: String,
    file_name: String,
) -> Result<String, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::toggle_content_item(&dir, &category, &file_name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_instance_content(
    state: State<'_, AppState>,
    id: String,
    category: String,
    file_name: String,
) -> Result<(), String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::delete_content_item(&dir, &category, &file_name))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn read_instance_log(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    let log_path = dir.join("logs").join("latest.log");
    tokio::task::spawn_blocking(move || instance_ops::read_log_tail(&log_path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bisect_instance_status(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<ModBisectState>, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    instance_ops::bisect_status(&dir)
}

#[tauri::command]
async fn bisect_instance_start(
    state: State<'_, AppState>,
    id: String,
    pinned: Vec<String>,
) -> Result<ModBisectState, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::bisect_start(&dir, pinned))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bisect_instance_step(
    state: State<'_, AppState>,
    id: String,
    crashed: bool,
) -> Result<ModBisectState, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::bisect_step(&dir, crashed))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bisect_instance_restore(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    tokio::task::spawn_blocking(move || instance_ops::bisect_restore(&dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_instance(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let existing = db::get_instance(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(inst) = existing
        && let Some(dir) = inst.instance_dir
    {
        db::remove_instance_dir_safe(&state.instances_root, std::path::Path::new(&dir), &inst.id)
            .await?;
    }
    db::delete_instance(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<AccountRecord>, String> {
    db::list_accounts(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_offline_account(
    state: State<'_, AppState>,
    username: String,
) -> Result<AccountRecord, String> {
    let trimmed = username.trim();
    if !db::is_valid_minecraft_username(trimmed) {
        return Err("Username must be 1–16 characters (letters, numbers, underscore)".to_string());
    }
    db::add_offline_account(&state.pool, trimmed)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_account(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let existing = db::get_account(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(acc) = existing
        && acc.account_type == "msa"
    {
        let _ = secrets::delete_msa_secrets(&acc.id).await;
    }
    db::delete_account(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_default_account(state: State<'_, AppState>, id: String) -> Result<(), String> {
    db::set_default_account(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_default_account(state: State<'_, AppState>) -> Result<(), String> {
    db::clear_default_account(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn move_account(
    state: State<'_, AppState>,
    id: String,
    move_up: bool,
) -> Result<Vec<AccountRecord>, String> {
    db::move_account(&state.pool, &id, move_up)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn msa_client_id_status(state: State<'_, AppState>) -> Result<MsaClientIdStatus, String> {
    if auth_msa::client_id_from_env().is_some() {
        return Ok(MsaClientIdStatus {
            configured: true,
            source: "env",
        });
    }
    let saved = db::get_setting(&state.pool, "msaClientId")
        .await
        .map_err(|e| e.to_string())?;
    if saved.is_some_and(|s| !s.trim().is_empty()) {
        return Ok(MsaClientIdStatus {
            configured: true,
            source: "settings",
        });
    }
    Ok(MsaClientIdStatus {
        configured: false,
        source: "none",
    })
}

#[tauri::command]
async fn msa_start_login(state: State<'_, AppState>) -> Result<MsaDeviceStartView, String> {
    let saved = db::get_setting(&state.pool, "msaClientId")
        .await
        .map_err(|e| e.to_string())?;
    let client_id = auth_msa::resolve_client_id(saved.as_deref())
        .ok_or_else(|| auth_msa::MsaAuthError::MissingClientId.to_string())?;

    let resp = auth_msa::request_device_code(&client_id)
        .await
        .map_err(|e| e.to_string())?;

    let interval = resp.interval.max(3);
    let expires_at_unix = now_unix_secs() + resp.expires_in as i64;
    let mut guard = state.pending_msa.lock().await;
    *guard = Some(PendingMsaLogin {
        client_id,
        device_code: resp.device_code,
        interval_secs: interval,
        expires_at_unix,
    });

    Ok(MsaDeviceStartView {
        user_code: resp.user_code,
        verification_uri: resp.verification_uri,
        expires_in: resp.expires_in,
        interval,
        message: resp.message,
    })
}

#[tauri::command]
async fn msa_poll_login(state: State<'_, AppState>) -> Result<MsaPollView, String> {
    let (client_id, device_code, interval_secs, expires_at) = {
        let guard = state.pending_msa.lock().await;
        match guard.as_ref() {
            Some(p) => (
                p.client_id.clone(),
                p.device_code.clone(),
                p.interval_secs,
                p.expires_at_unix,
            ),
            None => {
                return Ok(MsaPollView {
                    status: "cancelled",
                    interval_secs: 5,
                    account: None,
                    message: Some("No active Microsoft sign-in session.".to_string()),
                });
            }
        }
    };

    if now_unix_secs() >= expires_at {
        let mut guard = state.pending_msa.lock().await;
        *guard = None;
        return Ok(MsaPollView {
            status: "expired",
            interval_secs,
            account: None,
            message: Some("Sign-in code expired. Please try again.".to_string()),
        });
    }

    match auth_msa::poll_device_code_token(&client_id, &device_code)
        .await
        .map_err(|e| e.to_string())?
    {
        DevicePollResult::Pending => Ok(MsaPollView {
            status: "pending",
            interval_secs,
            account: None,
            message: None,
        }),
        DevicePollResult::SlowDown => {
            let next_interval = interval_secs + 5;
            let mut guard = state.pending_msa.lock().await;
            if let Some(p) = guard.as_mut() {
                p.interval_secs = next_interval;
            }
            Ok(MsaPollView {
                status: "slowDown",
                interval_secs: next_interval,
                account: None,
                message: None,
            })
        }
        DevicePollResult::Expired => {
            let mut guard = state.pending_msa.lock().await;
            *guard = None;
            Ok(MsaPollView {
                status: "expired",
                interval_secs,
                account: None,
                message: Some("Sign-in code expired.".to_string()),
            })
        }
        DevicePollResult::Declined => {
            let mut guard = state.pending_msa.lock().await;
            *guard = None;
            Ok(MsaPollView {
                status: "declined",
                interval_secs,
                account: None,
                message: Some("Sign-in request was declined.".to_string()),
            })
        }
        DevicePollResult::Failed(msg) => {
            let mut guard = state.pending_msa.lock().await;
            *guard = None;
            Ok(MsaPollView {
                status: "failed",
                interval_secs,
                account: None,
                message: Some(msg),
            })
        }
        DevicePollResult::Authorized(tokens) => {
            {
                let mut guard = state.pending_msa.lock().await;
                *guard = None;
            }
            let (session_secrets, summary) = auth_msa::complete_msa_login(&client_id, tokens)
                .await
                .map_err(|e| e.to_string())?;
            let account = db::upsert_msa_account(
                &state.pool,
                &summary.username,
                summary.uuid.as_deref(),
                summary.skin_url.as_deref(),
                summary.cape_url.as_deref(),
                summary.owns_minecraft,
            )
            .await
            .map_err(|e| e.to_string())?;

            if let Err(err) = secrets::store_msa_secrets(&account.id, &session_secrets).await {
                return Err(format!(
                    "Signed in, but failed to store tokens in OS keyring: {err}"
                ));
            }

            Ok(MsaPollView {
                status: "authorized",
                interval_secs,
                account: Some(account),
                message: None,
            })
        }
    }
}

#[tauri::command]
async fn msa_cancel_login(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.pending_msa.lock().await;
    *guard = None;
    Ok(())
}

#[tauri::command]
async fn msa_refresh_account(state: State<'_, AppState>, id: String) -> Result<AccountRecord, String> {
    let account = db::get_account(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Account not found".to_string())?;
    if account.account_type != "msa" {
        return Err("Only Microsoft accounts can be refreshed.".to_string());
    }

    let stored = secrets::load_msa_secrets(&account.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No stored session found in OS keyring. Please sign in again.".to_string())?;

    let saved = db::get_setting(&state.pool, "msaClientId")
        .await
        .map_err(|e| e.to_string())?;
    let client_id = if !stored.msa_client_id.trim().is_empty() {
        stored.msa_client_id.clone()
    } else {
        auth_msa::resolve_client_id(saved.as_deref())
            .ok_or_else(|| auth_msa::MsaAuthError::MissingClientId.to_string())?
    };

    let (new_secrets, summary) = auth_msa::refresh_msa_session(&client_id, &stored)
        .await
        .map_err(|e| e.to_string())?;
    secrets::store_msa_secrets(&account.id, &new_secrets)
        .await
        .map_err(|e| e.to_string())?;

    db::update_account_profile(
        &state.pool,
        &account.id,
        &summary.username,
        summary.uuid.as_deref(),
        summary.skin_url.as_deref(),
        summary.cape_url.as_deref(),
        summary.owns_minecraft,
    )
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "Account disappeared during refresh".to_string())
}

#[tauri::command]
async fn discover_java(state: State<'_, AppState>) -> Result<Vec<DiscoveredJava>, String> {
    let found = java::discover_java_installs_with_root(Some(&state.java_root)).await;
    db::persist_java_installs(&state.pool, &found)
        .await
        .map_err(|e| e.to_string())?;
    Ok(found)
}

#[tauri::command]
async fn install_java_runtime(
    state: State<'_, AppState>,
    major: u32,
) -> Result<Vec<DiscoveredJava>, String> {
    if !matches!(major, 8 | 17 | 21 | 25) {
        return Err("Supported Java versions are 8, 17, 21, and 25.".to_string());
    }
    mc_runtime::download_temurin_java(major, &state.java_root)
        .await
        .map_err(|e| e.to_string())?;
    let found = java::discover_java_installs_with_root(Some(&state.java_root)).await;
    db::persist_java_installs(&state.pool, &found)
        .await
        .map_err(|e| e.to_string())?;
    Ok(found)
}

#[tauri::command]
async fn list_running_instances(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let guard = state.running_games.lock().await;
    Ok(guard.keys().cloned().collect())
}

#[tauri::command]
async fn kill_instance(state: State<'_, AppState>, instance_id: String) -> Result<(), String> {
    let tx = {
        let mut guard = state.running_games.lock().await;
        guard.remove(&instance_id)
    };
    if let Some(kill_tx) = tx {
        let _ = kill_tx.send(());
        return Ok(());
    }
    Err("Instance is not currently running.".to_string())
}

#[tauri::command]
async fn launch_instance(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: LaunchInstancePayload,
) -> Result<(), String> {
    let inst = db::get_instance(&state.pool, &payload.instance_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Instance not found.".to_string())?;
    if inst.edition != "java" {
        return Err("Use the Bedrock launcher for Bedrock Edition instances.".to_string());
    }

    {
        let guard = state.running_games.lock().await;
        if guard.contains_key(&inst.id) {
            return Err("This instance is already running.".to_string());
        }
    }

    let accounts = db::list_accounts(&state.pool)
        .await
        .map_err(|e| e.to_string())?;
    let account = if let Some(req_id) = payload.account_id.as_deref() {
        accounts.into_iter().find(|a| a.id == req_id)
    } else {
        accounts
            .iter()
            .find(|a| a.is_default)
            .cloned()
            .or_else(|| accounts.into_iter().next())
    }
    .ok_or_else(|| "Add an account in Settings → Accounts before launching.".to_string())?;

    let auth = if account.account_type == "msa" {
        let mut stored = secrets::load_msa_secrets(&account.id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Microsoft session not found in OS keyring. Sign in again.".to_string())?;
        let mut username = account.username.clone();
        let mut uuid = account.uuid.clone().unwrap_or_default();
        let mut owns_mc = account.owns_minecraft;

        if stored.mc_expires_at <= now_unix_secs() + 60 {
            let saved = db::get_setting(&state.pool, "msaClientId")
                .await
                .map_err(|e| e.to_string())?;
            let client_id = if !stored.msa_client_id.trim().is_empty() {
                stored.msa_client_id.clone()
            } else {
                auth_msa::resolve_client_id(saved.as_deref())
                    .ok_or_else(|| auth_msa::MsaAuthError::MissingClientId.to_string())?
            };
            let (new_secrets, summary) = auth_msa::refresh_msa_session(&client_id, &stored)
                .await
                .map_err(|e| e.to_string())?;
            secrets::store_msa_secrets(&account.id, &new_secrets)
                .await
                .map_err(|e| e.to_string())?;
            let _ = db::update_account_profile(
                &state.pool,
                &account.id,
                &summary.username,
                summary.uuid.as_deref(),
                summary.skin_url.as_deref(),
                summary.cape_url.as_deref(),
                summary.owns_minecraft,
            )
            .await;
            stored = new_secrets;
            username = summary.username;
            uuid = summary.uuid.unwrap_or_default();
            owns_mc = summary.owns_minecraft;
        }
        if !owns_mc {
            return Err("This Microsoft account does not own Minecraft Java Edition.".to_string());
        }
        if uuid.is_empty() {
            return Err("Microsoft account has no Minecraft Java profile.".to_string());
        }
        LaunchAuthContext {
            username,
            uuid: uuid.replace('-', ""),
            access_token: stored.mc_access_token,
            user_type: "msa",
        }
    } else {
        LaunchAuthContext {
            username: account.username.clone(),
            uuid: mc_runtime::offline_player_uuid(&account.username),
            access_token: "0".to_string(),
            user_type: "legacy",
        }
    };

    let instance_dir = match inst.instance_dir {
        Some(ref dir) => PathBuf::from(dir),
        None => db::ensure_instance_dir(&state.instances_root, &inst.id, &inst.name).await?,
    };

    let pool = state.pool.clone();
    let meta_root = state.meta_root.clone();
    let java_root = state.java_root.clone();
    let running_games = state.running_games.clone();
    let quick_play = payload.quick_play;
    let instance_id = inst.id.clone();

    tokio::spawn(async move {
        let _ = app.emit(
            "launch-state",
            LaunchStateEvent {
                instance_id: instance_id.clone(),
                status: "preparing",
                exit_code: None,
                crash_diagnosis: None,
                message: Some("Preparing game files...".to_string()),
            },
        );

        let mut java_installs = java::discover_java_installs_with_root(Some(&java_root)).await;
        if java_installs.is_empty()
            && let Ok(cached) = db::list_java_installs(&pool).await
        {
            java_installs = cached
                .into_iter()
                .map(|j| DiscoveredJava {
                    path: j.path,
                    version: j.version,
                    arch: j.arch,
                })
                .collect();
        }
        let _ = db::persist_java_installs(&pool, &java_installs).await;

        if !matches!(inst.loader.as_str(), "vanilla" | "fabric" | "quilt") {
            let _ = app.emit(
                "launch-log",
                LaunchLogEvent {
                    instance_id: instance_id.clone(),
                    line: format!(
                        "[PrismFork] Note: mod loader '{}' installer arrives in a follow-up slice; launching base Minecraft {}.",
                        inst.loader, inst.game_version
                    ),
                },
            );
        }

        let app_progress = app.clone();
        let id_progress = instance_id.clone();
        let prepared = match mc_runtime::prepare_java_launch(
            &meta_root,
            &instance_dir,
            &inst.game_version,
            &inst.loader,
            inst.loader_version.as_deref(),
            inst.memory_mb,
            &java_installs,
            inst.java_path.as_deref(),
            &auth,
            quick_play.as_ref(),
            move |p| {
                let _ = app_progress.emit(
                    "launch-progress",
                    LaunchProgressEvent {
                        instance_id: id_progress.clone(),
                        stage: p.stage,
                        message: p.message,
                        current: p.current,
                        total: p.total,
                    },
                );
            },
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                let _ = app.emit(
                    "launch-state",
                    LaunchStateEvent {
                        instance_id,
                        status: "crashed",
                        exit_code: None,
                        crash_diagnosis: None,
                        message: Some(e.to_string()),
                    },
                );
                return;
            }
        };

        let (kill_tx, kill_rx) = oneshot::channel();
        {
            let mut guard = running_games.lock().await;
            guard.insert(instance_id.clone(), kill_tx);
        }

        let started_at = now_unix_secs();
        let _ = app.emit(
            "launch-state",
            LaunchStateEvent {
                instance_id: instance_id.clone(),
                status: "running",
                exit_code: None,
                crash_diagnosis: None,
                message: Some(format!("Running Minecraft {}", inst.game_version)),
            },
        );

        let mut tail: VecDeque<String> = VecDeque::with_capacity(128);
        let app_log = app.clone();
        let id_log = instance_id.clone();
        let run_res = launch::spawn_java_managed(
            &prepared.java_path,
            &prepared.working_dir,
            &prepared.jvm_args,
            &prepared.main_class,
            &prepared.game_args,
            kill_rx,
            |line| {
                if tail.len() >= 120 {
                    tail.pop_front();
                }
                tail.push_back(line.clone());
                let _ = app_log.emit(
                    "launch-log",
                    LaunchLogEvent {
                        instance_id: id_log.clone(),
                        line,
                    },
                );
            },
        )
        .await;

        {
            let mut guard = running_games.lock().await;
            guard.remove(&instance_id);
        }

        let ended_at = now_unix_secs();
        let _ = db::record_playtime(&pool, &instance_id, started_at, ended_at).await;

        match run_res {
            Ok(code) if code == Some(0) => {
                let _ = app.emit(
                    "launch-state",
                    LaunchStateEvent {
                        instance_id,
                        status: "stopped",
                        exit_code: code,
                        crash_diagnosis: None,
                        message: Some("Game exited cleanly.".to_string()),
                    },
                );
            }
            Ok(code) => {
                let joined = tail.into_iter().collect::<Vec<_>>().join("\n");
                let diag = logs::diagnose_crash(&joined);
                let crash_diagnosis = if diag.is_empty() {
                    None
                } else {
                    Some(diag.to_string())
                };
                let _ = app.emit(
                    "launch-state",
                    LaunchStateEvent {
                        instance_id,
                        status: "crashed",
                        exit_code: code,
                        crash_diagnosis,
                        message: Some(format!("Game exited with code {}.", code.unwrap_or(-1))),
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "launch-state",
                    LaunchStateEvent {
                        instance_id,
                        status: "crashed",
                        exit_code: None,
                        crash_diagnosis: None,
                        message: Some(format!("Failed to start Java: {e}")),
                    },
                );
            }
        }
    });

    Ok(())
}

#[tauri::command]
async fn list_cached_java(state: State<'_, AppState>) -> Result<Vec<JavaInstallRecord>, String> {
    db::list_java_installs(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_mojang_versions(
    state: State<'_, AppState>,
    include_snapshots: bool,
    force_refresh: Option<bool>,
) -> Result<Vec<MojangVersionSummary>, String> {
    meta::fetch_mojang_versions_cached(
        &state.meta_root,
        include_snapshots,
        force_refresh.unwrap_or(false),
    )
    .await
}

#[tauri::command]
async fn get_setting(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    if !is_valid_setting_key(&key) {
        return Err("Invalid setting key".to_string());
    }
    db::get_setting(&state.pool, &key)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_all_settings(state: State<'_, AppState>) -> Result<BTreeMap<String, String>, String> {
    db::get_all_settings(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    if !is_valid_setting_key(&key) {
        return Err("Invalid setting key".to_string());
    }
    if value.len() > 4096 {
        return Err("Setting value is too long".to_string());
    }
    db::set_setting(&state.pool, &key, &value)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn merge_server_properties(existing: String, updates: BTreeMap<String, String>) -> String {
    server_props::merge_server_properties(&existing, &updates)
}

#[tauri::command]
fn mod_bisect_start(enabled_mods: Vec<String>, pinned: Vec<String>) -> ModBisectState {
    ModBisectState::start(enabled_mods, pinned)
}

#[tauri::command]
fn mod_bisect_step(mut state: ModBisectState, crashed: bool) -> ModBisectState {
    state.record_result(crashed);
    state
}

#[tauri::command]
async fn scan_worlds(saves_dir: String) -> Vec<DiscoveredWorld> {
    play_hub::scan_worlds(std::path::Path::new(&saves_dir)).await
}

#[tauri::command]
async fn play_hub_scan(state: State<'_, AppState>) -> Result<PlayHubSnapshot, String> {
    let instances = db::list_instances(&state.pool)
        .await
        .map_err(|e| e.to_string())?;
    let targets: Vec<(String, String, PathBuf)> = instances
        .into_iter()
        .filter(|i| i.edition == "java")
        .filter_map(|i| i.instance_dir.map(|d| (i.id, i.name, PathBuf::from(d))))
        .collect();
    Ok(play_hub::scan_all_instances(&targets).await)
}

#[tauri::command]
async fn list_servers(state: State<'_, AppState>) -> Result<Vec<LocalServerRecord>, String> {
    Ok(servers::list_servers(&state.servers_root))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateServerPayload {
    name: String,
    server_type: String,
    mc_version: String,
    memory_mb: i64,
    port: u16,
    eula_accepted: bool,
}

#[tauri::command]
async fn create_server(
    state: State<'_, AppState>,
    payload: CreateServerPayload,
) -> Result<LocalServerRecord, String> {
    servers::create_server(
        &state.servers_root,
        servers::CreateServerParams {
            name: &payload.name,
            server_type: &payload.server_type,
            mc_version: &payload.mc_version,
            memory_mb: payload.memory_mb,
            port: payload.port,
            eula_accepted: payload.eula_accepted,
        },
    )
    .await
}

#[tauri::command]
async fn delete_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    {
        let guard = state.running_servers.lock().await;
        if guard.contains_key(&id) {
            return Err("Stop the server before deleting it.".to_string());
        }
    }
    servers::delete_server_safe(&state.servers_root, &id).await
}

#[tauri::command]
async fn read_server_props(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let rec = servers::get_server_by_id(&state.servers_root, &id)
        .ok_or_else(|| "Server not found.".to_string())?;
    servers::read_server_properties(std::path::Path::new(&rec.dir))
}

#[tauri::command]
async fn save_server_props(
    state: State<'_, AppState>,
    id: String,
    content: String,
) -> Result<(), String> {
    let rec = servers::get_server_by_id(&state.servers_root, &id)
        .ok_or_else(|| "Server not found.".to_string())?;
    servers::save_server_properties(std::path::Path::new(&rec.dir), &content)
}

#[tauri::command]
async fn list_running_servers(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.running_servers.lock().await.keys().cloned().collect())
}

#[tauri::command]
async fn start_server(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let rec = servers::get_server_by_id(&state.servers_root, &id)
        .ok_or_else(|| "Server not found.".to_string())?;
    if !rec.eula_accepted {
        return Err("Mojang EULA has not been accepted for this server.".to_string());
    }
    {
        let guard = state.running_servers.lock().await;
        if guard.contains_key(&id) {
            return Err("Server is already running.".to_string());
        }
    }

    let java_installs = java::discover_java_installs_with_root(Some(&state.java_root)).await;
    let picked = mc_runtime::pick_java_for_major(&java_installs, 17)
        .or_else(|| java_installs.first())
        .ok_or_else(|| "No Java runtime found. Install Java in Settings → Java.".to_string())?;
    let java_path = PathBuf::from(&picked.path);
    let server_dir = PathBuf::from(&rec.dir);
    let memory_mb = rec.memory_mb;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<String>(64);
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let (kill_tx, kill_rx) = oneshot::channel::<()>();

    {
        let mut guard = state.running_servers.lock().await;
        guard.insert(
            id.clone(),
            RunningServerHandle {
                cmd_tx,
                stop_tx: Some(stop_tx),
                kill_tx: Some(kill_tx),
            },
        );
    }

    let running_servers = state.running_servers.clone();
    let _ = app.emit(
        "server-state",
        ServerStateEvent {
            server_id: id.clone(),
            status: "running",
            message: Some("Server started.".to_string()),
        },
    );

    tokio::spawn(async move {
        let app_log = app.clone();
        let id_log = id.clone();
        let res = servers::spawn_server_managed(
            &java_path,
            &server_dir,
            memory_mb,
            cmd_rx,
            stop_rx,
            kill_rx,
            move |line| {
                let _ = app_log.emit(
                    "server-log",
                    ServerLogEvent {
                        server_id: id_log.clone(),
                        line,
                    },
                );
            },
        )
        .await;

        running_servers.lock().await.remove(&id);
        match res {
            Ok(Some(0)) => {
                let _ = app.emit(
                    "server-state",
                    ServerStateEvent {
                        server_id: id,
                        status: "stopped",
                        message: Some("Server stopped cleanly.".to_string()),
                    },
                );
            }
            Ok(code) => {
                let _ = app.emit(
                    "server-state",
                    ServerStateEvent {
                        server_id: id,
                        status: "crashed",
                        message: Some(format!("Server exited with code {}.", code.unwrap_or(-1))),
                    },
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "server-state",
                    ServerStateEvent {
                        server_id: id,
                        status: "crashed",
                        message: Some(format!("Failed to start server: {e}")),
                    },
                );
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn send_server_command(
    state: State<'_, AppState>,
    id: String,
    command: String,
) -> Result<(), String> {
    let tx = {
        let guard = state.running_servers.lock().await;
        guard.get(&id).map(|h| h.cmd_tx.clone())
    }
    .ok_or_else(|| "Server is not running.".to_string())?;
    tx.send(command)
        .await
        .map_err(|_| "Failed to send command to server.".to_string())
}

#[tauri::command]
async fn stop_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let tx = {
        let mut guard = state.running_servers.lock().await;
        guard.get_mut(&id).and_then(|h| h.stop_tx.take())
    }
    .ok_or_else(|| "Server is not running or already stopping.".to_string())?;
    let _ = tx.send(());
    Ok(())
}

#[tauri::command]
async fn kill_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let tx = {
        let mut guard = state.running_servers.lock().await;
        guard.get_mut(&id).and_then(|h| h.kill_tx.take())
    }
    .ok_or_else(|| "Server is not running.".to_string())?;
    let _ = tx.send(());
    Ok(())
}

#[tauri::command]
async fn backup_server(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let rec = servers::get_server_by_id(&state.servers_root, &id)
        .ok_or_else(|| "Server not found.".to_string())?;
    let dir = PathBuf::from(rec.dir);
    let ts = now_unix_secs();
    let out = tokio::task::spawn_blocking(move || servers::backup_server_worlds(&dir, ts))
        .await
        .map_err(|e| e.to_string())??;
    Ok(out.to_string_lossy().to_string())
}

#[tauri::command]
async fn list_server_backups(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ServerBackupItem>, String> {
    let rec = servers::get_server_by_id(&state.servers_root, &id)
        .ok_or_else(|| "Server not found.".to_string())?;
    Ok(servers::list_server_backups(std::path::Path::new(&rec.dir)))
}

#[tauri::command]
fn get_lan_address() -> String {
    servers::local_lan_ip()
}

#[tauri::command]
async fn coop_check_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<CoopStatusView, String> {
    let (_inst, dir) = require_instance_dir(&state, &instance_id).await?;
    let e4mc_installed = coop::is_e4mc_installed(&dir);
    let link = coop::scan_latest_log_for_coop_link(&dir.join("logs").join("latest.log")).await;
    Ok(CoopStatusView {
        e4mc_installed,
        link,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBedrockPayload {
    name: String,
    group_name: Option<String>,
    icon_key: Option<String>,
    memory_mb: i64,
    package_family_name: String,
    is_uwp: bool,
    is_gdk: bool,
    version: String,
    channel: String,
    install_location: Option<String>,
    selected_entry: Option<BedrockCatalogEntry>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BedrockProgressEvent {
    stage: String,
    message: String,
    current: u64,
    total: u64,
}

#[tauri::command]
fn list_custom_icons(state: State<'_, AppState>) -> Vec<CustomIconEntry> {
    instance_ops::list_custom_icons(&state.data_dir.join("icons"))
}

#[tauri::command]
async fn install_custom_icon(
    state: State<'_, AppState>,
    src_path: String,
) -> Result<CustomIconEntry, String> {
    let icons_dir = state.data_dir.join("icons");
    tokio::task::spawn_blocking(move || {
        instance_ops::install_custom_icon(&icons_dir, std::path::Path::new(&src_path))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_custom_icon(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let icons_dir = state.data_dir.join("icons");
    tokio::task::spawn_blocking(move || instance_ops::delete_custom_icon(&icons_dir, &key))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn bedrock_probe_runtime() -> BedrockRuntimeStatus {
    bedrock_runtime::probe_bedrock_runtime()
}

#[tauri::command]
async fn list_bedrock_versions(
    state: State<'_, AppState>,
    force_refresh: bool,
) -> Result<Vec<BedrockCatalogEntry>, String> {
    Ok(bedrock_runtime::list_bedrock_versions(&state.data_dir, force_refresh).await)
}

#[tauri::command]
async fn create_bedrock_instance(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: CreateBedrockPayload,
) -> Result<InstanceRecord, String> {
    let family = payload.package_family_name.trim().to_string();
    if family.is_empty() {
        return Err("PackageFamilyName cannot be empty.".to_string());
    }
    let name = payload.name.trim().to_string();
    if name.is_empty() {
        return Err("Instance name cannot be empty.".to_string());
    }

    let mut install_location = payload
        .install_location
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    let mut is_uwp = payload.is_uwp;
    let mut is_gdk = payload.is_gdk;
    if let Some(entry) = payload.selected_entry.as_ref()
        && !entry.is_installed
    {
        let app_handle = app.clone();
        install_location = bedrock_runtime::install_bedrock_package(
            &state.data_dir,
            entry,
            |stage, message, current, total| {
                let _ = app_handle.emit(
                    "bedrock-progress",
                    BedrockProgressEvent {
                        stage: stage.to_string(),
                        message: message.to_string(),
                        current,
                        total,
                    },
                );
            },
        )
        .await?;
        is_uwp = entry.is_uwp;
        is_gdk = entry.is_gdk;
    }

    let channel_lower = if payload.channel.eq_ignore_ascii_case("preview")
        || family.eq_ignore_ascii_case(bedrock_runtime::BEDROCK_PREVIEW_FAMILY)
    {
        "preview"
    } else {
        "release"
    };
    let icon_key = payload
        .icon_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("bedrock");
    let created = db::create_instance_with_dir(
        &state.pool,
        &state.instances_root,
        db::NewInstanceParams {
            name: &name,
            edition: "bedrock",
            game_version: payload.version.trim(),
            loader: channel_lower,
            loader_version: None,
            memory_mb: payload.memory_mb,
            group_name: payload.group_name.as_deref().unwrap_or(""),
            icon_key: Some(icon_key),
        },
    )
    .await?;

    if let Some(ref dir_s) = created.instance_dir {
        let meta = BedrockInstanceMeta {
            package_family_name: family,
            channel: payload.channel.trim().to_string(),
            version: payload.version.trim().to_string(),
            is_uwp,
            is_gdk,
            install_location,
        };
        bedrock_runtime::save_bedrock_instance_meta(std::path::Path::new(dir_s), &meta)?;
    }

    Ok(created)
}

#[tauri::command]
async fn bedrock_launch_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<String, String> {
    let (inst, dir) = require_instance_dir(&state, &instance_id).await?;
    if inst.edition != "bedrock" {
        return Err("Selected instance is not a Bedrock Edition instance.".to_string());
    }
    bedrock_runtime::launch_bedrock(&inst.loader, &dir)
}

#[tauri::command]
async fn check_launcher_update() -> Result<Option<ParsedReleaseInfo>, String> {
    updater::check_github_update(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_launcher_news() -> Result<Vec<NewsEntry>, String> {
    news::fetch_releases_news()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_atlauncher(query: String) -> Result<Vec<ExternalPackHit>, String> {
    thirdparty_packs::search_atlauncher(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_ftb(query: String) -> Result<Vec<ExternalPackHit>, String> {
    thirdparty_packs::search_ftb(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_technic(query: String) -> Result<Vec<ExternalPackHit>, String> {
    thirdparty_packs::search_technic(&query)
        .await
        .map_err(|e| e.to_string())
}

async fn load_valid_mc_token(state: &State<'_, AppState>, account_id: &str) -> Result<String, String> {
    let acc = db::get_account(&state.pool, account_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Account not found.".to_string())?;
    if acc.account_type != "msa" {
        return Err("Only Microsoft accounts support skins & capes.".to_string());
    }
    let stored = secrets::load_msa_secrets(&acc.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No stored session in OS keyring. Sign in again.".to_string())?;
    if stored.mc_expires_at > now_unix_secs() + 60 {
        return Ok(stored.mc_access_token);
    }
    let saved = db::get_setting(&state.pool, "msaClientId")
        .await
        .map_err(|e| e.to_string())?;
    let client_id = if !stored.msa_client_id.trim().is_empty() {
        stored.msa_client_id.clone()
    } else {
        auth_msa::resolve_client_id(saved.as_deref())
            .ok_or_else(|| auth_msa::MsaAuthError::MissingClientId.to_string())?
    };
    let (new_secrets, _summary) = auth_msa::refresh_msa_session(&client_id, &stored)
        .await
        .map_err(|e| e.to_string())?;
    secrets::store_msa_secrets(&acc.id, &new_secrets)
        .await
        .map_err(|e| e.to_string())?;
    Ok(new_secrets.mc_access_token)
}

#[tauri::command]
async fn list_account_capes(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<Vec<CapeEntry>, String> {
    let token = load_valid_mc_token(&state, &account_id).await?;
    skins::fetch_capes(&token).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_account_cape(
    state: State<'_, AppState>,
    account_id: String,
    cape_id: String,
) -> Result<(), String> {
    let token = load_valid_mc_token(&state, &account_id).await?;
    skins::set_active_cape(&token, &cape_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn upload_account_skin(
    state: State<'_, AppState>,
    account_id: String,
    png_path: String,
    variant: String,
) -> Result<Option<String>, String> {
    let token = load_valid_mc_token(&state, &account_id).await?;
    let skin_url = skins::upload_skin_file(&token, std::path::Path::new(png_path.trim()), &variant)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(acc) = db::get_account(&state.pool, &account_id)
        .await
        .map_err(|e| e.to_string())?
    {
        let _ = db::update_account_profile(
            &state.pool,
            &acc.id,
            &acc.username,
            acc.uuid.as_deref(),
            skin_url.as_deref().or(acc.skin_url.as_deref()),
            acc.cape_url.as_deref(),
            acc.owns_minecraft,
        )
        .await;
    }
    Ok(skin_url)
}

#[tauri::command]
fn open_data_folder(state: State<'_, AppState>, subfolder: Option<String>) -> Result<(), String> {
    let target = match subfolder.as_deref() {
        None | Some("") => state.data_dir.clone(),
        Some("instances") => state.instances_root.clone(),
        Some("java") => state.java_root.clone(),
        Some("servers") => state.servers_root.clone(),
        Some(sub) if matches!(sub, "mods" | "icons" | "skins" | "exports" | "logs" | "templates") => {
            state.data_dir.join(sub)
        }
        Some(other) => return Err(format!("Unsupported launcher folder: {other}")),
    };
    let _ = std::fs::create_dir_all(&target);
    instance_ops::open_folder_native(&target)
}

#[tauri::command]
async fn coop_install_e4mc(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<String>, String> {
    let (inst, dir) = require_instance_dir(&state, &instance_id).await?;
    let versions = modrinth::list_project_versions(
        "e4mc",
        Some(inst.loader.as_str()),
        Some(inst.game_version.as_str()),
    )
    .await
    .map_err(|e| e.to_string())?;
    let first = versions
        .first()
        .ok_or_else(|| format!("No compatible e4mc release found for {} {}.", inst.loader, inst.game_version))?;
    modrinth::install_version_into_instance(
        &dir,
        "mods",
        &first.id,
        Some(inst.loader.as_str()),
        Some(inst.game_version.as_str()),
        true,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_coop_link(log_path: String) -> Option<String> {
    coop::scan_latest_log_for_coop_link(std::path::Path::new(&log_path)).await
}

#[tauri::command]
async fn get_playtime_stats(state: State<'_, AppState>) -> Result<PlaytimeStats, String> {
    db::get_playtime_stats(&state.pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn search_modrinth(
    query: String,
    project_type: Option<String>,
    loader: Option<String>,
    game_version: Option<String>,
    index: Option<String>,
    limit: u32,
    offset: Option<u32>,
) -> Result<Vec<ModrinthProjectHit>, String> {
    let loaders = loader
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("vanilla"))
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    let game_versions = game_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    modrinth::search_projects_with_filters(&ModrinthSearchFilters {
        query,
        project_type,
        loaders,
        game_versions,
        categories: Vec::new(),
        client_side: false,
        server_side: false,
        open_source: false,
        index: index.unwrap_or_else(|| "relevance".to_string()),
        limit,
        offset: offset.unwrap_or(0),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_modrinth_categories(project_type: String) -> Result<Vec<ModrinthCategoryTag>, String> {
    modrinth::fetch_categories(&project_type)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_modrinth_advanced(
    filters: ModrinthSearchFilters,
) -> Result<Vec<ModrinthProjectHit>, String> {
    modrinth::search_projects_with_filters(&filters)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_modrinth_project(project_id: String) -> Result<ModrinthProjectDetails, String> {
    modrinth::fetch_project(&project_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn lookup_modrinth_version_for_file(
    state: State<'_, AppState>,
    id: String,
    category: String,
    file_name: String,
) -> Result<Option<ModrinthVersion>, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    if !matches!(category.as_str(), "mods" | "resourcepacks" | "shaderpacks" | "datapacks") {
        return Err(format!("Unsupported category: {category}"));
    }
    if !instance_ops::is_safe_single_segment_name(&file_name) {
        return Err(format!("Unsafe filename: {file_name}"));
    }
    let path = dir.join(&category).join(&file_name);
    modrinth::lookup_version_by_file_sha1(&path)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_instance_mod_lock(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
    locked: bool,
) -> Result<bool, String> {
    let (_inst, dir) = require_instance_dir(&state, &id).await?;
    instance_ops::set_mod_lock(&dir, &file_name, locked)
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    instance_ops::open_https_url_native(&url)
}

#[tauri::command]
async fn list_curseforge_files(
    mod_id: u64,
    game_version: Option<String>,
) -> Result<Vec<CurseForgeFileEntry>, String> {
    let key = resolve_curseforge_key().await?;
    curseforge::list_mod_files(&key, mod_id, game_version.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallCurseForgeContentPayload {
    instance_id: String,
    category: String,
    mod_id: u64,
    file_id: u64,
}

#[tauri::command]
async fn install_curseforge_content(
    state: State<'_, AppState>,
    payload: InstallCurseForgeContentPayload,
) -> Result<String, String> {
    let key = resolve_curseforge_key().await?;
    let (_inst, dir) = require_instance_dir(&state, &payload.instance_id).await?;
    curseforge::install_mod_file_into_instance(
        &key,
        payload.mod_id,
        payload.file_id,
        &dir,
        &payload.category,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_modrinth_versions(
    project_id: String,
    loader: Option<String>,
    game_version: Option<String>,
) -> Result<Vec<ModrinthVersion>, String> {
    modrinth::list_project_versions(&project_id, loader.as_deref(), game_version.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallModrinthContentPayload {
    instance_id: String,
    category: String,
    version_id: String,
    install_deps: bool,
}

#[tauri::command]
async fn install_modrinth_content(
    state: State<'_, AppState>,
    payload: InstallModrinthContentPayload,
) -> Result<Vec<String>, String> {
    let (inst, dir) = require_instance_dir(&state, &payload.instance_id).await?;
    modrinth::install_version_into_instance(
        &dir,
        &payload.category,
        &payload.version_id,
        Some(inst.loader.as_str()),
        Some(inst.game_version.as_str()),
        payload.install_deps,
    )
    .await
    .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallModpackPayload {
    version_id: String,
    name: Option<String>,
    group_name: Option<String>,
}

#[tauri::command]
async fn install_modrinth_modpack(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: InstallModpackPayload,
) -> Result<InstanceRecord, String> {
    let ver = modrinth::fetch_version(&payload.version_id)
        .await
        .map_err(|e| e.to_string())?;
    let file = modrinth::pick_primary_file(&ver)
        .ok_or_else(|| "Modpack version has no downloadable .mrpack file.".to_string())?;
    let tmp_mrpack = std::env::temp_dir().join(format!("prismfork_{}.mrpack", now_unix_secs()));
    let client = meta::http_client().map_err(|e| e.to_string())?;
    mc_runtime::download_file_verified(&client, &file.url, &tmp_mrpack, file.hashes.sha1.as_deref())
        .await
        .map_err(|e| e.to_string())?;

    let res = import_mrpack_from_path(
        &app,
        &state,
        &tmp_mrpack,
        payload.name.as_deref(),
        payload.group_name.as_deref().unwrap_or(""),
    )
    .await;
    let _ = tokio::fs::remove_file(&tmp_mrpack).await;
    res
}

async fn resolve_default_memory_mb(pool: &SqlitePool) -> i64 {
    db::get_setting(pool, "defaultMemoryMb")
        .await
        .ok()
        .flatten()
        .and_then(|s| s.parse::<i64>().ok())
        .map(|m| m.clamp(512, 65536))
        .unwrap_or(4096)
}

async fn import_mrpack_from_path(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    path: &std::path::Path,
    name_override: Option<&str>,
    group_name: &str,
) -> Result<InstanceRecord, String> {
    let summary = modpacks::inspect_mrpack(path).map_err(|e| e.to_string())?;
    let final_name = name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&summary.name)
        .to_string();
    let default_mem = resolve_default_memory_mb(&state.pool).await;

    let inst = db::create_instance_with_dir(
        &state.pool,
        &state.instances_root,
        db::NewInstanceParams {
            name: &final_name,
            edition: "java",
            game_version: &summary.game_version,
            loader: &summary.loader,
            loader_version: summary.loader_version.as_deref(),
            memory_mb: default_mem,
            group_name,
            icon_key: Some("modrinth"),
        },
    )
    .await?;

    let dir = PathBuf::from(
        inst.instance_dir
            .as_deref()
            .ok_or_else(|| "Instance directory missing.".to_string())?,
    );
    let app_clone = app.clone();
    let inst_id = inst.id.clone();
    let install_res = modpacks::install_mrpack_into_instance(path, &dir, move |p| {
        let _ = app_clone.emit(
            "launch-progress",
            LaunchProgressEvent {
                instance_id: inst_id.clone(),
                stage: p.stage,
                message: p.message,
                current: p.current,
                total: p.total,
            },
        );
    })
    .await;

    if let Err(e) = install_res {
        let _ = db::remove_instance_dir_safe(&state.instances_root, &dir, &inst.id).await;
        let _ = db::delete_instance(&state.pool, &inst.id).await;
        return Err(e.to_string());
    }
    Ok(inst)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportLocalArchivePayload {
    file_path: String,
    name: Option<String>,
    group_name: Option<String>,
    game_version: Option<String>,
}

#[tauri::command]
async fn import_local_archive(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    payload: ImportLocalArchivePayload,
) -> Result<InstanceRecord, String> {
    let path = PathBuf::from(payload.file_path.trim());
    if !path.is_file() {
        return Err("Archive file not found.".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "mrpack" {
        return import_mrpack_from_path(
            &app,
            &state,
            &path,
            payload.name.as_deref(),
            payload.group_name.as_deref().unwrap_or(""),
        )
        .await;
    }
    if ext != "zip" {
        return Err("Supported archive formats: .mrpack, .zip".to_string());
    }
    let fallback_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Instance");
    let final_name = payload
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);
    let mc_ver = payload
        .game_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1.21.4");
    let default_mem = resolve_default_memory_mb(&state.pool).await;
    let inst = db::create_instance_with_dir(
        &state.pool,
        &state.instances_root,
        db::NewInstanceParams {
            name: final_name,
            edition: "java",
            game_version: mc_ver,
            loader: "vanilla",
            loader_version: None,
            memory_mb: default_mem,
            group_name: payload.group_name.as_deref().unwrap_or(""),
            icon_key: Some("grass"),
        },
    )
    .await?;
    let dir = PathBuf::from(
        inst.instance_dir
            .as_deref()
            .ok_or_else(|| "Instance directory missing.".to_string())?,
    );
    let res = tokio::task::spawn_blocking(move || modpacks::import_generic_zip(&path, &dir))
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = res {
        let dir_rm = PathBuf::from(inst.instance_dir.as_deref().unwrap_or(""));
        let _ = db::remove_instance_dir_safe(&state.instances_root, &dir_rm, &inst.id).await;
        let _ = db::delete_instance(&state.pool, &inst.id).await;
        return Err(e.to_string());
    }
    Ok(inst)
}

const CURSEFORGE_KEYRING_NAME: &str = "curseforge_api_key";

#[tauri::command]
async fn curseforge_key_status() -> Result<MsaClientIdStatus, String> {
    if curseforge::api_key_from_env().is_some() {
        return Ok(MsaClientIdStatus {
            configured: true,
            source: "env",
        });
    }
    let stored = secrets::load_named_secret(CURSEFORGE_KEYRING_NAME)
        .await
        .map_err(|e| e.to_string())?;
    if stored.is_some_and(|s| !s.trim().is_empty()) {
        return Ok(MsaClientIdStatus {
            configured: true,
            source: "settings",
        });
    }
    Ok(MsaClientIdStatus {
        configured: false,
        source: "none",
    })
}

#[tauri::command]
async fn set_curseforge_api_key(api_key: String) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return secrets::delete_named_secret(CURSEFORGE_KEYRING_NAME)
            .await
            .map_err(|e| e.to_string());
    }
    secrets::store_named_secret(CURSEFORGE_KEYRING_NAME, trimmed)
        .await
        .map_err(|e| e.to_string())
}

async fn resolve_curseforge_key() -> Result<String, String> {
    let stored = secrets::load_named_secret(CURSEFORGE_KEYRING_NAME)
        .await
        .map_err(|e| e.to_string())?;
    curseforge::resolve_api_key(stored.as_deref())
        .ok_or_else(|| curseforge::CurseForgeError::MissingApiKey.to_string())
}

#[tauri::command]
async fn fetch_curseforge_categories(class_id: u32) -> Result<Vec<CurseForgeCategory>, String> {
    let key = resolve_curseforge_key().await?;
    curseforge::fetch_categories(&key, class_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_curseforge_description(mod_id: u64) -> Result<String, String> {
    let key = resolve_curseforge_key().await?;
    curseforge::fetch_mod_description(&key, mod_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn search_curseforge(
    query: String,
    class_id: Option<u32>,
    game_version: Option<String>,
    loader: Option<String>,
    loaders: Option<Vec<String>>,
    category_ids: Option<Vec<u32>>,
    sort_by: Option<String>,
    sort_field: Option<u32>,
    limit: u32,
    offset: Option<u32>,
) -> Result<Vec<CurseForgeModHit>, String> {
    let key = resolve_curseforge_key().await?;
    let effective_loaders = loaders.unwrap_or_else(|| {
        loader
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| vec![s.to_string()])
            .unwrap_or_default()
    });
    let effective_sort = sort_field.unwrap_or_else(|| match sort_by.as_deref().unwrap_or("featured") {
        "downloads" => 6,
        "updated" => 3,
        "follows" | "popularity" => 2,
        "name" => 4,
        "author" => 5,
        "category" => 7,
        "game_version" => 8,
        "newest" => 11,
        _ => 1,
    });
    curseforge::search_mods_advanced(
        &key,
        &query,
        class_id,
        game_version.as_deref(),
        &effective_loaders,
        category_ids.as_deref().unwrap_or(&[]),
        effective_sort,
        limit,
        offset.unwrap_or(0),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn curseforge_identify_mods(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<CurseForgeFingerprintMatch>, String> {
    let key = resolve_curseforge_key().await?;
    let (_inst, dir) = require_instance_dir(&state, &instance_id).await?;
    curseforge::identify_mods_in_dir(&key, &dir.join("mods"))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_paper_versions() -> Result<Vec<String>, String> {
    server_jar::fetch_paper_versions()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ping_minecraft_server(host: String, port: u16) -> ServerPingResult {
    server_ping::ping_server(&host, port, 2000).await
}

fn main() {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("PrismFork");
    let db_path = data_dir.join("prismfork.sqlite");
    let instances_root = data_dir.join("instances");
    let servers_root = data_dir.join("servers");
    let meta_root = data_dir.join("meta");
    let java_root = data_dir.join("java");

    let rt = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
    let pool = rt
        .block_on(db::init_pool(&db_path))
        .expect("failed to initialize SQLite database");

    tauri::Builder::default()
        .manage(AppState {
            pool,
            data_dir,
            instances_root,
            servers_root,
            meta_root,
            java_root,
            pending_msa: Mutex::new(None),
            running_games: Arc::new(Mutex::new(HashMap::new())),
            running_servers: Arc::new(Mutex::new(HashMap::new())),
        })
        .invoke_handler(tauri::generate_handler![
            get_launcher_info,
            list_instances,
            create_instance,
            update_instance,
            set_instance_group,
            copy_instance,
            export_instance,
            open_instance_folder,
            create_instance_shortcut,
            delete_instance,
            fetch_loader_versions,
            pick_local_file,
            add_instance_content_file,
            check_instance_mod_updates,
            apply_instance_mod_updates,
            has_instance_mods_rollback,
            restore_instance_mods_rollback,
            list_instance_servers,
            save_instance_servers,
            list_instance_content,
            toggle_instance_content,
            delete_instance_content,
            read_instance_log,
            bisect_instance_status,
            bisect_instance_start,
            bisect_instance_step,
            bisect_instance_restore,
            launch_instance,
            kill_instance,
            list_running_instances,
            list_accounts,
            add_offline_account,
            delete_account,
            set_default_account,
            clear_default_account,
            move_account,
            msa_client_id_status,
            msa_start_login,
            msa_poll_login,
            msa_cancel_login,
            msa_refresh_account,
            discover_java,
            install_java_runtime,
            list_cached_java,
            fetch_mojang_versions,
            get_setting,
            get_all_settings,
            set_setting,
            merge_server_properties,
            mod_bisect_start,
            mod_bisect_step,
            scan_worlds,
            play_hub_scan,
            list_servers,
            create_server,
            delete_server,
            read_server_props,
            save_server_props,
            list_running_servers,
            start_server,
            send_server_command,
            stop_server,
            kill_server,
            backup_server,
            list_server_backups,
            get_lan_address,
            scan_coop_link,
            coop_check_instance,
            coop_install_e4mc,
            bedrock_probe_runtime,
            list_bedrock_versions,
            create_bedrock_instance,
            bedrock_launch_instance,
            list_custom_icons,
            install_custom_icon,
            delete_custom_icon,
            check_launcher_update,
            fetch_launcher_news,
            open_data_folder,
            search_atlauncher,
            search_ftb,
            search_technic,
            list_account_capes,
            set_account_cape,
            upload_account_skin,
            get_playtime_stats,
            search_modrinth,
            search_modrinth_advanced,
            fetch_modrinth_categories,
            fetch_modrinth_project,
            lookup_modrinth_version_for_file,
            set_instance_mod_lock,
            open_external_url,
            list_modrinth_versions,
            list_curseforge_files,
            install_curseforge_content,
            install_modrinth_content,
            install_modrinth_modpack,
            import_local_archive,
            curseforge_key_status,
            set_curseforge_api_key,
            fetch_curseforge_categories,
            fetch_curseforge_description,
            search_curseforge,
            curseforge_identify_mods,
            get_paper_versions,
            ping_minecraft_server,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PrismFork");
}
