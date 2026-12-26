// SPDX-License-Identifier: GPL-3.0-only
//! SQLite database schema, idempotent migrations, safe instance folder management,
//! and async CRUD helpers.

use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const INSTANCE_MARKER_FILE: &str = ".prismfork_instance";
const INSTANCE_SUBDIRS: &[&str] = &[
    "mods",
    "saves",
    "screenshots",
    "logs",
    "resourcepacks",
    "shaderpacks",
    "datapacks",
];

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct InstanceRecord {
    pub id: String,
    pub name: String,
    pub edition: String, // "java" | "bedrock"
    pub game_version: String,
    pub loader: String, // "vanilla" | "fabric" | "quilt" | "forge" | "neoforge" | "liteloader" | "release" | "preview"
    pub loader_version: Option<String>,
    pub java_path: Option<String>,
    pub memory_mb: i64,
    pub group_name: String,
    pub icon_key: String,
    pub notes: String,
    pub instance_dir: Option<String>,
    pub last_played: Option<i64>,
    pub total_playtime_secs: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AccountRecord {
    pub id: String,
    pub username: String,
    pub account_type: String, // "msa" | "offline"
    pub is_default: bool,
    pub uuid: Option<String>,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
    pub owns_minecraft: bool,
    pub sort_order: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct JavaInstallRecord {
    pub path: String,
    pub version: String,
    pub arch: String,
    pub discovered_at: i64,
}

pub async fn init_pool(db_path: &Path) -> Result<SqlitePool, sqlx::Error> {
    if let Some(parent) = db_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let url = format!("sqlite://{}?mode=rwc", db_path.display());
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await?;
    run_migrations(&pool).await?;
    Ok(pool)
}

async fn table_columns(pool: &SqlitePool, table: &str) -> Result<HashSet<String>, sqlx::Error> {
    // Table name is strictly internal static string.
    let sql = format!("PRAGMA table_info({table})");
    let rows: Vec<(i64, String, String, i64, Option<String>, i64)> =
        sqlx::query_as(&sql).fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| r.1).collect())
}

async fn ensure_column(
    pool: &SqlitePool,
    existing: &HashSet<String>,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), sqlx::Error> {
    if existing.contains(column) {
        return Ok(());
    }
    let sql = format!("ALTER TABLE {table} ADD COLUMN {column} {definition}");
    sqlx::query(&sql).execute(pool).await?;
    Ok(())
}

async fn run_migrations(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS instances (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            edition TEXT NOT NULL CHECK(edition IN ('java', 'bedrock')),
            game_version TEXT NOT NULL,
            loader TEXT NOT NULL DEFAULT 'vanilla',
            loader_version TEXT,
            java_path TEXT,
            memory_mb INTEGER NOT NULL DEFAULT 2048,
            group_name TEXT NOT NULL DEFAULT '',
            icon_key TEXT NOT NULL DEFAULT 'default',
            notes TEXT NOT NULL DEFAULT '',
            instance_dir TEXT,
            last_played INTEGER,
            total_playtime_secs INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    let inst_cols = table_columns(pool, "instances").await?;
    ensure_column(pool, &inst_cols, "instances", "group_name", "TEXT NOT NULL DEFAULT ''").await?;
    ensure_column(pool, &inst_cols, "instances", "icon_key", "TEXT NOT NULL DEFAULT 'default'").await?;
    ensure_column(pool, &inst_cols, "instances", "notes", "TEXT NOT NULL DEFAULT ''").await?;
    ensure_column(pool, &inst_cols, "instances", "instance_dir", "TEXT").await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS accounts (
            id TEXT PRIMARY KEY NOT NULL,
            username TEXT NOT NULL,
            account_type TEXT NOT NULL CHECK(account_type IN ('msa', 'offline')),
            is_default INTEGER NOT NULL DEFAULT 0,
            uuid TEXT,
            skin_url TEXT,
            cape_url TEXT,
            owns_minecraft INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    let acc_cols = table_columns(pool, "accounts").await?;
    ensure_column(pool, &acc_cols, "accounts", "uuid", "TEXT").await?;
    ensure_column(pool, &acc_cols, "accounts", "skin_url", "TEXT").await?;
    ensure_column(pool, &acc_cols, "accounts", "cape_url", "TEXT").await?;
    ensure_column(pool, &acc_cols, "accounts", "owns_minecraft", "INTEGER NOT NULL DEFAULT 0").await?;
    ensure_column(pool, &acc_cols, "accounts", "sort_order", "INTEGER NOT NULL DEFAULT 0").await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY NOT NULL,
            value TEXT NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS playtime_sessions (
            id TEXT PRIMARY KEY NOT NULL,
            instance_id TEXT NOT NULL,
            started_at INTEGER NOT NULL,
            ended_at INTEGER,
            duration_secs INTEGER NOT NULL DEFAULT 0,
            FOREIGN KEY(instance_id) REFERENCES instances(id) ON DELETE CASCADE
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS java_installs (
            path TEXT PRIMARY KEY NOT NULL,
            version TEXT NOT NULL,
            arch TEXT NOT NULL,
            discovered_at INTEGER NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

/// Converts an instance name into a safe single-segment directory slug.
pub fn safe_instance_slug(name: &str) -> String {
    let mut slug = String::with_capacity(48);
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if slug.len() >= 48 {
            break;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            slug.push(ch);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches(['-', '.']);
    if trimmed.is_empty() {
        "instance".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Normalizes a group name so empty/default labels map to `""` (Ungrouped).
pub fn normalize_group_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("no group") || trimmed.eq_ignore_ascii_case("ungrouped") {
        String::new()
    } else {
        trimmed.chars().take(64).collect()
    }
}

/// Creates a dedicated, marker-stamped instance directory strictly below `instances_root`.
pub async fn ensure_instance_dir(
    instances_root: &Path,
    instance_id: &str,
    name: &str,
) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(instances_root)
        .await
        .map_err(|e| format!("Failed to create instances root: {e}"))?;
    let canon_root = tokio::fs::canonicalize(instances_root)
        .await
        .map_err(|e| format!("Failed to resolve instances root: {e}"))?;

    let base_slug = safe_instance_slug(name);
    let short_id: String = instance_id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let mut candidate = canon_root.join(&base_slug);
    if tokio::fs::metadata(&candidate).await.is_ok() {
        candidate = canon_root.join(format!("{base_slug}-{short_id}"));
    }

    tokio::fs::create_dir_all(&candidate)
        .await
        .map_err(|e| format!("Failed to create instance directory: {e}"))?;
    let canon_dir = tokio::fs::canonicalize(&candidate)
        .await
        .map_err(|e| format!("Failed to resolve instance directory: {e}"))?;

    if canon_dir == canon_root || canon_dir.parent() != Some(canon_root.as_path()) {
        return Err("Refusing to create instance outside instances root".to_string());
    }

    let marker_path = canon_dir.join(INSTANCE_MARKER_FILE);
    tokio::fs::write(&marker_path, instance_id.as_bytes())
        .await
        .map_err(|e| format!("Failed to write instance marker: {e}"))?;

    for sub in INSTANCE_SUBDIRS {
        tokio::fs::create_dir_all(canon_dir.join(sub))
            .await
            .map_err(|e| format!("Failed to create {sub}/ directory: {e}"))?;
    }

    Ok(canon_dir)
}

/// Safely removes an instance directory only if it sits strictly one level inside
/// `instances_root` and its `.prismfork_instance` marker matches `expected_id`.
pub async fn remove_instance_dir_safe(
    instances_root: &Path,
    target_dir: &Path,
    expected_id: &str,
) -> Result<(), String> {
    if tokio::fs::symlink_metadata(target_dir).await.is_err() {
        return Ok(());
    }
    let canon_root = tokio::fs::canonicalize(instances_root)
        .await
        .map_err(|e| format!("Failed to resolve instances root: {e}"))?;
    let canon_target = tokio::fs::canonicalize(target_dir)
        .await
        .map_err(|e| format!("Failed to resolve instance directory: {e}"))?;

    if canon_target == canon_root
        || !canon_target.starts_with(&canon_root)
        || canon_target.parent() != Some(canon_root.as_path())
    {
        return Err("Refusing to delete path outside instances root".to_string());
    }

    let marker = tokio::fs::read_to_string(canon_target.join(INSTANCE_MARKER_FILE))
        .await
        .map_err(|_| "Refusing to delete directory missing instance marker".to_string())?;
    if marker.trim() != expected_id {
        return Err("Refusing to delete directory with mismatched instance marker".to_string());
    }

    tokio::fs::remove_dir_all(&canon_target)
        .await
        .map_err(|e| format!("Failed to delete instance directory: {e}"))?;
    Ok(())
}

pub async fn list_instances(pool: &SqlitePool) -> Result<Vec<InstanceRecord>, sqlx::Error> {
    sqlx::query_as::<_, InstanceRecord>(
        "SELECT id, name, edition, game_version, loader, loader_version, java_path, memory_mb, group_name, icon_key, notes, instance_dir, last_played, total_playtime_secs, created_at FROM instances ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn get_instance(pool: &SqlitePool, id: &str) -> Result<Option<InstanceRecord>, sqlx::Error> {
    sqlx::query_as::<_, InstanceRecord>(
        "SELECT id, name, edition, game_version, loader, loader_version, java_path, memory_mb, group_name, icon_key, notes, instance_dir, last_played, total_playtime_secs, created_at FROM instances WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Normalizes an instance icon key to a safe identifier (defaults to `"grass"`).
pub fn normalize_icon_key(raw: Option<&str>) -> String {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("default")
        || trimmed.len() > 40
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        "grass".to_string()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

pub struct NewInstanceParams<'a> {
    pub name: &'a str,
    pub edition: &'a str,
    pub game_version: &'a str,
    pub loader: &'a str,
    pub loader_version: Option<&'a str>,
    pub memory_mb: i64,
    pub group_name: &'a str,
    pub icon_key: Option<&'a str>,
}

pub struct InstanceUpdateParams<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub game_version: &'a str,
    pub loader: &'a str,
    pub loader_version: Option<&'a str>,
    pub java_path: Option<&'a str>,
    pub memory_mb: i64,
    pub group_name: &'a str,
    pub notes: &'a str,
    pub icon_key: Option<&'a str>,
}

pub async fn create_instance_with_dir(
    pool: &SqlitePool,
    instances_root: &Path,
    params: NewInstanceParams<'_>,
) -> Result<InstanceRecord, String> {
    let now = chrono::Utc::now().timestamp();
    let id = Uuid::new_v4().to_string();
    let dir = ensure_instance_dir(instances_root, &id, params.name).await?;
    let dir_str = dir.to_string_lossy().to_string();

    let rec = InstanceRecord {
        id,
        name: params.name.trim().to_string(),
        edition: params.edition.to_string(),
        game_version: params.game_version.trim().to_string(),
        loader: params.loader.to_string(),
        loader_version: params.loader_version.map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string),
        java_path: None,
        memory_mb: params.memory_mb.clamp(512, 65536),
        group_name: normalize_group_name(params.group_name),
        icon_key: normalize_icon_key(params.icon_key),
        notes: String::new(),
        instance_dir: Some(dir_str),
        last_played: None,
        total_playtime_secs: 0,
        created_at: now,
    };

    let res = sqlx::query(
        "INSERT INTO instances (id, name, edition, game_version, loader, loader_version, java_path, memory_mb, group_name, icon_key, notes, instance_dir, last_played, total_playtime_secs, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.name)
    .bind(&rec.edition)
    .bind(&rec.game_version)
    .bind(&rec.loader)
    .bind(&rec.loader_version)
    .bind(&rec.java_path)
    .bind(rec.memory_mb)
    .bind(&rec.group_name)
    .bind(&rec.icon_key)
    .bind(&rec.notes)
    .bind(&rec.instance_dir)
    .bind(rec.last_played)
    .bind(rec.total_playtime_secs)
    .bind(rec.created_at)
    .execute(pool)
    .await;

    if let Err(e) = res {
        let _ = remove_instance_dir_safe(instances_root, &dir, &rec.id).await;
        return Err(e.to_string());
    }

    Ok(rec)
}

pub async fn delete_instance(pool: &SqlitePool, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM instances WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn update_instance(
    pool: &SqlitePool,
    params: InstanceUpdateParams<'_>,
) -> Result<Option<InstanceRecord>, String> {
    let name = params.name.trim();
    if name.is_empty() {
        return Err("Instance name cannot be empty.".to_string());
    }
    let game_version = params.game_version.trim();
    if game_version.is_empty() {
        return Err("Minecraft version cannot be empty.".to_string());
    }
    let loader_version = params
        .loader_version
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let java_path = params.java_path.map(str::trim).filter(|s| !s.is_empty());
    let group_name = normalize_group_name(params.group_name);
    let memory_mb = params.memory_mb.clamp(512, 65536);

    if let Some(raw_icon) = params.icon_key {
        let icon_key = normalize_icon_key(Some(raw_icon));
        sqlx::query(
            "UPDATE instances SET name = ?, game_version = ?, loader = ?, loader_version = ?, java_path = ?, memory_mb = ?, group_name = ?, notes = ?, icon_key = ? WHERE id = ?",
        )
        .bind(name)
        .bind(game_version)
        .bind(params.loader.trim())
        .bind(loader_version)
        .bind(java_path)
        .bind(memory_mb)
        .bind(group_name)
        .bind(params.notes)
        .bind(icon_key)
        .bind(params.id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    } else {
        sqlx::query(
            "UPDATE instances SET name = ?, game_version = ?, loader = ?, loader_version = ?, java_path = ?, memory_mb = ?, group_name = ?, notes = ? WHERE id = ?",
        )
        .bind(name)
        .bind(game_version)
        .bind(params.loader.trim())
        .bind(loader_version)
        .bind(java_path)
        .bind(memory_mb)
        .bind(group_name)
        .bind(params.notes)
        .bind(params.id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    }

    get_instance(pool, params.id)
        .await
        .map_err(|e| e.to_string())
}

pub async fn set_instance_group(
    pool: &SqlitePool,
    id: &str,
    group_name: &str,
) -> Result<Option<InstanceRecord>, sqlx::Error> {
    let normalized = normalize_group_name(group_name);
    sqlx::query("UPDATE instances SET group_name = ? WHERE id = ?")
        .bind(normalized)
        .bind(id)
        .execute(pool)
        .await?;
    get_instance(pool, id).await
}

pub async fn insert_copied_instance(
    pool: &SqlitePool,
    source: &InstanceRecord,
    new_id: &str,
    new_name: &str,
    new_dir: &Path,
) -> Result<InstanceRecord, sqlx::Error> {
    let now = chrono::Utc::now().timestamp();
    let rec = InstanceRecord {
        id: new_id.to_string(),
        name: new_name.trim().to_string(),
        edition: source.edition.clone(),
        game_version: source.game_version.clone(),
        loader: source.loader.clone(),
        loader_version: source.loader_version.clone(),
        java_path: source.java_path.clone(),
        memory_mb: source.memory_mb,
        group_name: source.group_name.clone(),
        icon_key: source.icon_key.clone(),
        notes: source.notes.clone(),
        instance_dir: Some(new_dir.to_string_lossy().to_string()),
        last_played: None,
        total_playtime_secs: 0,
        created_at: now,
    };
    sqlx::query(
        "INSERT INTO instances (id, name, edition, game_version, loader, loader_version, java_path, memory_mb, group_name, icon_key, notes, instance_dir, last_played, total_playtime_secs, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.name)
    .bind(&rec.edition)
    .bind(&rec.game_version)
    .bind(&rec.loader)
    .bind(&rec.loader_version)
    .bind(&rec.java_path)
    .bind(rec.memory_mb)
    .bind(&rec.group_name)
    .bind(&rec.icon_key)
    .bind(&rec.notes)
    .bind(&rec.instance_dir)
    .bind(rec.last_played)
    .bind(rec.total_playtime_secs)
    .bind(rec.created_at)
    .execute(pool)
    .await?;
    Ok(rec)
}

pub async fn record_playtime(
    pool: &SqlitePool,
    instance_id: &str,
    started_at: i64,
    ended_at: i64,
) -> Result<(), sqlx::Error> {
    let duration = (ended_at - started_at).max(0);
    let session_id = Uuid::new_v4().to_string();
    let mut tx = pool.begin().await?;

    sqlx::query(
        "INSERT INTO playtime_sessions (id, instance_id, started_at, ended_at, duration_secs) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(session_id)
    .bind(instance_id)
    .bind(started_at)
    .bind(ended_at)
    .bind(duration)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE instances SET last_played = ?, total_playtime_secs = total_playtime_secs + ? WHERE id = ?",
    )
    .bind(ended_at)
    .bind(duration)
    .bind(instance_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn list_accounts(pool: &SqlitePool) -> Result<Vec<AccountRecord>, sqlx::Error> {
    sqlx::query_as::<_, AccountRecord>(
        "SELECT id, username, account_type, is_default, uuid, skin_url, cape_url, owns_minecraft, sort_order, created_at FROM accounts ORDER BY sort_order ASC, is_default DESC, created_at DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn get_account(pool: &SqlitePool, id: &str) -> Result<Option<AccountRecord>, sqlx::Error> {
    sqlx::query_as::<_, AccountRecord>(
        "SELECT id, username, account_type, is_default, uuid, skin_url, cape_url, owns_minecraft, sort_order, created_at FROM accounts WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

async fn next_account_sort_order(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let row: (Option<i64>,) = sqlx::query_as("SELECT MAX(sort_order) FROM accounts")
        .fetch_one(pool)
        .await?;
    Ok(row.0.unwrap_or(-1) + 1)
}

pub async fn add_offline_account(
    pool: &SqlitePool,
    username: &str,
) -> Result<AccountRecord, sqlx::Error> {
    let now = chrono::Utc::now().timestamp();
    let sort_order = next_account_sort_order(pool).await?;
    let rec = AccountRecord {
        id: Uuid::new_v4().to_string(),
        username: username.trim().to_string(),
        account_type: "offline".to_string(),
        is_default: false,
        uuid: None,
        skin_url: None,
        cape_url: None,
        owns_minecraft: false,
        sort_order,
        created_at: now,
    };

    sqlx::query(
        "INSERT INTO accounts (id, username, account_type, is_default, uuid, skin_url, cape_url, owns_minecraft, sort_order, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.username)
    .bind(&rec.account_type)
    .bind(rec.is_default)
    .bind(&rec.uuid)
    .bind(&rec.skin_url)
    .bind(&rec.cape_url)
    .bind(rec.owns_minecraft)
    .bind(rec.sort_order)
    .bind(rec.created_at)
    .execute(pool)
    .await?;

    Ok(rec)
}

pub async fn upsert_msa_account(
    pool: &SqlitePool,
    username: &str,
    uuid: Option<&str>,
    skin_url: Option<&str>,
    cape_url: Option<&str>,
    owns_minecraft: bool,
) -> Result<AccountRecord, sqlx::Error> {
    let existing: Option<AccountRecord> = if let Some(u) = uuid.filter(|s| !s.is_empty()) {
        sqlx::query_as::<_, AccountRecord>(
            "SELECT id, username, account_type, is_default, uuid, skin_url, cape_url, owns_minecraft, sort_order, created_at FROM accounts WHERE account_type = 'msa' AND uuid = ?",
        )
        .bind(u)
        .fetch_optional(pool)
        .await?
    } else {
        None
    };

    if let Some(mut acc) = existing {
        acc.username = username.to_string();
        acc.skin_url = skin_url.map(ToString::to_string);
        acc.cape_url = cape_url.map(ToString::to_string);
        acc.owns_minecraft = owns_minecraft;
        sqlx::query(
            "UPDATE accounts SET username = ?, skin_url = ?, cape_url = ?, owns_minecraft = ? WHERE id = ?",
        )
        .bind(&acc.username)
        .bind(&acc.skin_url)
        .bind(&acc.cape_url)
        .bind(acc.owns_minecraft)
        .bind(&acc.id)
        .execute(pool)
        .await?;
        return Ok(acc);
    }

    let now = chrono::Utc::now().timestamp();
    let sort_order = next_account_sort_order(pool).await?;
    let count_row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM accounts")
        .fetch_one(pool)
        .await?;
    let is_default = count_row.0 == 0;

    let rec = AccountRecord {
        id: Uuid::new_v4().to_string(),
        username: username.to_string(),
        account_type: "msa".to_string(),
        is_default,
        uuid: uuid.map(ToString::to_string),
        skin_url: skin_url.map(ToString::to_string),
        cape_url: cape_url.map(ToString::to_string),
        owns_minecraft,
        sort_order,
        created_at: now,
    };

    sqlx::query(
        "INSERT INTO accounts (id, username, account_type, is_default, uuid, skin_url, cape_url, owns_minecraft, sort_order, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.username)
    .bind(&rec.account_type)
    .bind(rec.is_default)
    .bind(&rec.uuid)
    .bind(&rec.skin_url)
    .bind(&rec.cape_url)
    .bind(rec.owns_minecraft)
    .bind(rec.sort_order)
    .bind(rec.created_at)
    .execute(pool)
    .await?;

    Ok(rec)
}

pub async fn update_account_profile(
    pool: &SqlitePool,
    id: &str,
    username: &str,
    uuid: Option<&str>,
    skin_url: Option<&str>,
    cape_url: Option<&str>,
    owns_minecraft: bool,
) -> Result<Option<AccountRecord>, sqlx::Error> {
    sqlx::query(
        "UPDATE accounts SET username = ?, uuid = ?, skin_url = ?, cape_url = ?, owns_minecraft = ? WHERE id = ?",
    )
    .bind(username)
    .bind(uuid)
    .bind(skin_url)
    .bind(cape_url)
    .bind(owns_minecraft)
    .bind(id)
    .execute(pool)
    .await?;
    get_account(pool, id).await
}

pub async fn set_default_account(pool: &SqlitePool, id: &str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE accounts SET is_default = 0")
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE accounts SET is_default = 1 WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_default_account(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE accounts SET is_default = 0")
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn move_account(pool: &SqlitePool, id: &str, move_up: bool) -> Result<Vec<AccountRecord>, sqlx::Error> {
    let mut accounts = list_accounts(pool).await?;
    if let Some(idx) = accounts.iter().position(|a| a.id == id) {
        let target_idx = if move_up {
            idx.saturating_sub(1)
        } else {
            (idx + 1).min(accounts.len().saturating_sub(1))
        };
        if idx != target_idx {
            accounts.swap(idx, target_idx);
            let mut tx = pool.begin().await?;
            for (pos, acc) in accounts.iter_mut().enumerate() {
                acc.sort_order = pos as i64;
                sqlx::query("UPDATE accounts SET sort_order = ? WHERE id = ?")
                    .bind(acc.sort_order)
                    .bind(&acc.id)
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
        }
    }
    Ok(accounts)
}

pub async fn delete_account(pool: &SqlitePool, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM accounts WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn persist_java_installs(
    pool: &SqlitePool,
    installs: &[crate::java::DiscoveredJava],
) -> Result<(), sqlx::Error> {
    let now = chrono::Utc::now().timestamp();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM java_installs")
        .execute(&mut *tx)
        .await?;
    for j in installs {
        sqlx::query(
            "INSERT INTO java_installs (path, version, arch, discovered_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&j.path)
        .bind(&j.version)
        .bind(&j.arch)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn list_java_installs(pool: &SqlitePool) -> Result<Vec<JavaInstallRecord>, sqlx::Error> {
    sqlx::query_as::<_, JavaInstallRecord>(
        "SELECT path, version, arch, discovered_at FROM java_installs ORDER BY version DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn get_setting(pool: &SqlitePool, key: &str) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(v,)| v))
}

pub async fn get_all_settings(pool: &SqlitePool) -> Result<BTreeMap<String, String>, sqlx::Error> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().collect())
}

pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

pub fn is_valid_minecraft_username(name: &str) -> bool {
    let len = name.len();
    (1..=16).contains(&len) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimeStats {
    pub total_secs: i64,
    pub java_secs: i64,
    pub bedrock_secs: i64,
    pub instance_count: i64,
    pub most_played_name: Option<String>,
}

pub async fn get_playtime_stats(pool: &SqlitePool) -> Result<PlaytimeStats, sqlx::Error> {
    let instances = list_instances(pool).await?;
    let mut java_secs = 0i64;
    let mut bedrock_secs = 0i64;
    let mut most_played: Option<(&str, i64)> = None;

    for inst in &instances {
        if inst.edition == "bedrock" {
            bedrock_secs += inst.total_playtime_secs;
        } else {
            java_secs += inst.total_playtime_secs;
        }
        if most_played.is_none_or(|(_, secs)| inst.total_playtime_secs > secs)
            && inst.total_playtime_secs > 0
        {
            most_played = Some((inst.name.as_str(), inst.total_playtime_secs));
        }
    }

    Ok(PlaytimeStats {
        total_secs: java_secs + bedrock_secs,
        java_secs,
        bedrock_secs,
        instance_count: instances.len() as i64,
        most_played_name: most_played.map(|(n, _)| n.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_minecraft_usernames() {
        assert!(is_valid_minecraft_username("Steve"));
        assert!(is_valid_minecraft_username("Player_123"));
        assert!(!is_valid_minecraft_username(""));
        assert!(!is_valid_minecraft_username("../evil"));
        assert!(!is_valid_minecraft_username("this_name_is_too_long_17"));
    }

    #[test]
    fn sanitizes_instance_slug_and_group() {
        assert_eq!(safe_instance_slug("Fabric 1.21.4!"), "Fabric-1-21-4");
        assert_eq!(safe_instance_slug("../../evil"), "evil");
        assert_eq!(safe_instance_slug("   "), "instance");
        assert_eq!(normalize_group_name("No group"), "");
        assert_eq!(normalize_group_name("Modpacks"), "Modpacks");
    }

    #[tokio::test]
    async fn creates_and_safely_deletes_instance_dir() {
        let root = std::env::temp_dir().join(format!("prismfork_db_test_{}", Uuid::new_v4()));
        let dir = ensure_instance_dir(&root, "inst-1234", "Test Pack").await.unwrap();
        assert!(dir.join("mods").is_dir());
        assert!(dir.join(INSTANCE_MARKER_FILE).is_file());
        assert!(remove_instance_dir_safe(&root, &dir, "wrong-id").await.is_err());
        assert!(dir.exists());
        assert!(remove_instance_dir_safe(&root, &root, "inst-1234").await.is_err());
        remove_instance_dir_safe(&root, &dir, "inst-1234").await.unwrap();
        assert!(!dir.exists());
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn migrates_and_reorders_accounts() {
        let db_path = std::env::temp_dir().join(format!("prismfork_sql_{}.sqlite", Uuid::new_v4()));
        let pool = init_pool(&db_path).await.unwrap();
        let a = add_offline_account(&pool, "Alice").await.unwrap();
        let b = add_offline_account(&pool, "Bob").await.unwrap();
        set_default_account(&pool, &b.id).await.unwrap();
        let list = move_account(&pool, &b.id, true).await.unwrap();
        assert_eq!(list[0].id, b.id);
        assert!(list[0].is_default);
        assert_eq!(list[1].id, a.id);
        clear_default_account(&pool).await.unwrap();
        assert!(list_accounts(&pool).await.unwrap().iter().all(|acc| !acc.is_default));
        set_setting(&pool, "locale", "vi").await.unwrap();
        assert_eq!(get_all_settings(&pool).await.unwrap().get("locale").map(String::as_str), Some("vi"));
        let _ = tokio::fs::remove_file(&db_path).await;
    }
}
