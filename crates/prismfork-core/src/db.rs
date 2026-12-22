// SPDX-License-Identifier: GPL-3.0-only
//! SQLite database schema, idempotent migrations, and async CRUD helpers.

use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct InstanceRecord {
    pub id: String,
    pub name: String,
    pub edition: String, // "java" | "bedrock"
    pub game_version: String,
    pub loader: String, // "vanilla" | "fabric" | "quilt" | "forge" | "neoforge"
    pub loader_version: Option<String>,
    pub java_path: Option<String>,
    pub memory_mb: i64,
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
            last_played INTEGER,
            total_playtime_secs INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS accounts (
            id TEXT PRIMARY KEY NOT NULL,
            username TEXT NOT NULL,
            account_type TEXT NOT NULL CHECK(account_type IN ('msa', 'offline')),
            is_default INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        "#,
    )
    .execute(pool)
    .await?;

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

pub async fn list_instances(pool: &SqlitePool) -> Result<Vec<InstanceRecord>, sqlx::Error> {
    sqlx::query_as::<_, InstanceRecord>(
        "SELECT id, name, edition, game_version, loader, loader_version, java_path, memory_mb, last_played, total_playtime_secs, created_at FROM instances ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn create_instance(
    pool: &SqlitePool,
    name: &str,
    edition: &str,
    game_version: &str,
    loader: &str,
    memory_mb: i64,
) -> Result<InstanceRecord, sqlx::Error> {
    let now = chrono::Utc::now().timestamp();
    let rec = InstanceRecord {
        id: Uuid::new_v4().to_string(),
        name: name.trim().to_string(),
        edition: edition.to_string(),
        game_version: game_version.trim().to_string(),
        loader: loader.to_string(),
        loader_version: None,
        java_path: None,
        memory_mb: memory_mb.clamp(512, 65536),
        last_played: None,
        total_playtime_secs: 0,
        created_at: now,
    };

    sqlx::query(
        "INSERT INTO instances (id, name, edition, game_version, loader, loader_version, java_path, memory_mb, last_played, total_playtime_secs, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.name)
    .bind(&rec.edition)
    .bind(&rec.game_version)
    .bind(&rec.loader)
    .bind(&rec.loader_version)
    .bind(&rec.java_path)
    .bind(rec.memory_mb)
    .bind(rec.last_played)
    .bind(rec.total_playtime_secs)
    .bind(rec.created_at)
    .execute(pool)
    .await?;

    Ok(rec)
}

pub async fn delete_instance(pool: &SqlitePool, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM instances WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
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
        "SELECT id, username, account_type, is_default, created_at FROM accounts ORDER BY is_default DESC, created_at DESC",
    )
    .fetch_all(pool)
    .await
}

pub async fn add_offline_account(
    pool: &SqlitePool,
    username: &str,
) -> Result<AccountRecord, sqlx::Error> {
    let now = chrono::Utc::now().timestamp();
    let rec = AccountRecord {
        id: Uuid::new_v4().to_string(),
        username: username.trim().to_string(),
        account_type: "offline".to_string(),
        is_default: false,
        created_at: now,
    };

    sqlx::query(
        "INSERT INTO accounts (id, username, account_type, is_default, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&rec.id)
    .bind(&rec.username)
    .bind(&rec.account_type)
    .bind(rec.is_default)
    .bind(rec.created_at)
    .execute(pool)
    .await?;

    Ok(rec)
}

pub async fn delete_account(pool: &SqlitePool, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM accounts WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_setting(pool: &SqlitePool, key: &str) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(v,)| v))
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
}
