// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use prismfork_core::{
    coop,
    db::{self, AccountRecord, InstanceRecord, PlaytimeStats},
    java::{self, DiscoveredJava},
    meta::{self, MojangVersionSummary},
    mod_bisect::ModBisectState,
    modrinth::{self, ModrinthProjectHit},
    play_hub::{self, DiscoveredWorld},
    server_jar,
    server_ping::{self, ServerPingResult},
    server_props,
    LauncherInfo,
};
use std::collections::BTreeMap;
use sqlx::SqlitePool;
use tauri::State;

struct AppState {
    pool: SqlitePool,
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

#[tauri::command]
async fn create_instance(
    state: State<'_, AppState>,
    name: String,
    edition: String,
    game_version: String,
    loader: String,
    memory_mb: i64,
) -> Result<InstanceRecord, String> {
    if name.trim().is_empty() {
        return Err("Instance name cannot be empty".to_string());
    }
    if edition != "java" && edition != "bedrock" {
        return Err("Invalid edition".to_string());
    }
    db::create_instance(&state.pool, &name, &edition, &game_version, &loader, memory_mb)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_instance(state: State<'_, AppState>, id: String) -> Result<(), String> {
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
    db::delete_account(&state.pool, &id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn discover_java() -> Result<Vec<DiscoveredJava>, String> {
    Ok(java::discover_java_installs().await)
}

#[tauri::command]
async fn fetch_mojang_versions(
    include_snapshots: bool,
) -> Result<Vec<MojangVersionSummary>, String> {
    meta::fetch_mojang_versions(include_snapshots)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_setting(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    db::get_setting(&state.pool, &key)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    db::set_setting(&state.pool, &key, &value)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn merge_server_properties(
    existing: String,
    updates: BTreeMap<String, String>,
) -> String {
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
async fn search_modrinth(
    query: String,
    project_type: Option<String>,
    limit: u32,
) -> Result<Vec<ModrinthProjectHit>, String> {
    modrinth::search_projects(&query, project_type.as_deref(), limit)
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
        .unwrap_or_else(|| std::env::temp_dir())
        .join("PrismFork");
    let db_path = data_dir.join("prismfork.sqlite");

    let rt = tokio::runtime::Runtime::new().expect("failed to create Tokio runtime");
    let pool = rt
        .block_on(db::init_pool(&db_path))
        .expect("failed to initialize SQLite database");

    tauri::Builder::default()
        .manage(AppState { pool })
        .invoke_handler(tauri::generate_handler![
            get_launcher_info,
            list_instances,
            create_instance,
            delete_instance,
            list_accounts,
            add_offline_account,
            delete_account,
            discover_java,
            fetch_mojang_versions,
            get_setting,
            set_setting,
            merge_server_properties,
            mod_bisect_start,
            mod_bisect_step,
            scan_worlds,
            scan_coop_link,
            get_playtime_stats,
            search_modrinth,
            get_paper_versions,
            ping_minecraft_server,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PrismFork");
}
