// SPDX-License-Identifier: GPL-3.0-only
//! Managed local Minecraft server hub: directory lifecycle, backups, LAN discovery,
//! and graceful `tokio` child process management with piped stdin/stdout/stderr.

use crate::db::safe_instance_slug;
use crate::logs::anonymize_log;
use crate::server_jar::download_server_jar;
use crate::server_props::merge_server_properties;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

const SERVER_MARKER_FILE: &str = ".prismfork_server";
const SERVER_META_FILE: &str = "server.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalServerRecord {
    pub id: String,
    pub name: String,
    pub server_type: String, // "vanilla" | "paper" | "fabric"
    pub mc_version: String,
    pub memory_mb: i64,
    pub port: u16,
    pub eula_accepted: bool,
    pub dir: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerBackupItem {
    pub file_name: String,
    pub size_bytes: u64,
}

pub fn list_servers(servers_root: &Path) -> Vec<LocalServerRecord> {
    let Ok(entries) = std::fs::read_dir(servers_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let meta_path = entry.path().join(SERVER_META_FILE);
        let Ok(bytes) = std::fs::read(&meta_path) else {
            continue;
        };
        if let Ok(rec) = serde_json::from_slice::<LocalServerRecord>(&bytes) {
            out.push(rec);
        }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    out
}

pub fn get_server_by_id(servers_root: &Path, id: &str) -> Option<LocalServerRecord> {
    list_servers(servers_root).into_iter().find(|s| s.id == id)
}

pub struct CreateServerParams<'a> {
    pub name: &'a str,
    pub server_type: &'a str,
    pub mc_version: &'a str,
    pub memory_mb: i64,
    pub port: u16,
    pub eula_accepted: bool,
}

pub async fn create_server(
    servers_root: &Path,
    params: CreateServerParams<'_>,
) -> Result<LocalServerRecord, String> {
    if params.name.trim().is_empty() {
        return Err("Server name cannot be empty.".to_string());
    }
    if !(1024..=65535).contains(&params.port) {
        return Err("Port must be between 1024 and 65535.".to_string());
    }
    tokio::fs::create_dir_all(servers_root)
        .await
        .map_err(|e| format!("Failed to create servers root: {e}"))?;
    let canon_root = tokio::fs::canonicalize(servers_root)
        .await
        .map_err(|e| format!("Failed to resolve servers root: {e}"))?;

    let id = Uuid::new_v4().to_string();
    let slug = safe_instance_slug(params.name);
    let mut dir = canon_root.join(&slug);
    if tokio::fs::metadata(&dir).await.is_ok() {
        dir = canon_root.join(format!("{slug}-{}", &id[..8]));
    }
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Failed to create server dir: {e}"))?;
    let canon_dir = tokio::fs::canonicalize(&dir)
        .await
        .map_err(|e| format!("Failed to resolve server dir: {e}"))?;
    if canon_dir.parent() != Some(canon_root.as_path()) {
        return Err("Refusing to create server outside servers root.".to_string());
    }

    tokio::fs::write(canon_dir.join(SERVER_MARKER_FILE), id.as_bytes())
        .await
        .map_err(|e| format!("Failed to write server marker: {e}"))?;

    let jar_path = canon_dir.join("server.jar");
    if let Err(e) = download_server_jar(params.server_type, params.mc_version, &jar_path).await {
        let _ = tokio::fs::remove_dir_all(&canon_dir).await;
        return Err(e.to_string());
    }

    let eula_val = if params.eula_accepted { "true" } else { "false" };
    let _ = tokio::fs::write(
        canon_dir.join("eula.txt"),
        format!("# Set by PrismFork user consent\neula={eula_val}\n"),
    )
    .await;

    let mut defaults = BTreeMap::new();
    defaults.insert("motd".to_string(), format!("{} — PrismFork Server", params.name.trim()));
    defaults.insert("server-port".to_string(), params.port.to_string());
    defaults.insert("online-mode".to_string(), "true".to_string());
    let props = merge_server_properties("# Minecraft server properties\n", &defaults);
    let _ = tokio::fs::write(canon_dir.join("server.properties"), props).await;

    let rec = LocalServerRecord {
        id,
        name: params.name.trim().to_string(),
        server_type: params.server_type.to_ascii_lowercase(),
        mc_version: params.mc_version.trim().to_string(),
        memory_mb: params.memory_mb.clamp(512, 65536),
        port: params.port,
        eula_accepted: params.eula_accepted,
        dir: canon_dir.to_string_lossy().to_string(),
        created_at: chrono::Utc::now().timestamp(),
    };
    let json = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
    tokio::fs::write(canon_dir.join(SERVER_META_FILE), json)
        .await
        .map_err(|e| format!("Failed to save server metadata: {e}"))?;
    Ok(rec)
}

pub async fn delete_server_safe(servers_root: &Path, id: &str) -> Result<(), String> {
    let Some(rec) = get_server_by_id(servers_root, id) else {
        return Err("Server not found.".to_string());
    };
    let canon_root = tokio::fs::canonicalize(servers_root)
        .await
        .map_err(|e| e.to_string())?;
    let canon_dir = tokio::fs::canonicalize(Path::new(&rec.dir))
        .await
        .map_err(|e| e.to_string())?;
    if canon_dir == canon_root
        || !canon_dir.starts_with(&canon_root)
        || canon_dir.parent() != Some(canon_root.as_path())
    {
        return Err("Refusing to delete server outside servers root.".to_string());
    }
    let marker = tokio::fs::read_to_string(canon_dir.join(SERVER_MARKER_FILE))
        .await
        .map_err(|_| "Refusing to delete server missing marker file.".to_string())?;
    if marker.trim() != id {
        return Err("Server marker mismatch.".to_string());
    }
    tokio::fs::remove_dir_all(&canon_dir)
        .await
        .map_err(|e| format!("Failed to delete server dir: {e}"))
}

pub fn read_server_properties(server_dir: &Path) -> Result<String, String> {
    let p = server_dir.join("server.properties");
    if !p.is_file() {
        return Ok(String::new());
    }
    std::fs::read_to_string(p).map_err(|e| e.to_string())
}

pub fn save_server_properties(server_dir: &Path, content: &str) -> Result<(), String> {
    let p = server_dir.join("server.properties");
    let tmp = p.with_extension("properties.tmp");
    std::fs::write(&tmp, content).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn zip_dir_recursive<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
) -> Result<(), String> {
    let opts = zip::write::SimpleFileOptions::default();
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = format!("{prefix}/{name}");
        if meta.is_dir() {
            zip_dir_recursive(zw, &path, &rel)?;
        } else if meta.is_file() {
            zw.start_file(&rel, opts).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            zw.write_all(&buf).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn backup_server_worlds(server_dir: &Path, timestamp: i64) -> Result<PathBuf, String> {
    let backups_dir = server_dir.join("backups");
    std::fs::create_dir_all(&backups_dir).map_err(|e| e.to_string())?;
    let out_path = backups_dir.join(format!("backup-{timestamp}.zip"));
    let out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(out_file);

    for world in ["world", "world_nether", "world_the_end"] {
        let p = server_dir.join(world);
        if p.is_dir() {
            zip_dir_recursive(&mut zw, &p, world)?;
        }
    }
    zw.finish().map_err(|e| e.to_string())?;
    Ok(out_path)
}

pub fn list_server_backups(server_dir: &Path) -> Vec<ServerBackupItem> {
    let Ok(entries) = std::fs::read_dir(server_dir.join("backups")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        out.push(ServerBackupItem {
            file_name,
            size_bytes: meta.len(),
        });
    }
    out.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    out
}

pub fn local_lan_ip() -> String {
    let sock = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return "127.0.0.1".to_string(),
    };
    if sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
    {
        return addr.ip().to_string();
    }
    "127.0.0.1".to_string()
}

pub async fn spawn_server_managed<F>(
    java_path: &Path,
    server_dir: &Path,
    memory_mb: i64,
    mut cmd_rx: mpsc::Receiver<String>,
    mut stop_rx: oneshot::Receiver<()>,
    mut kill_rx: oneshot::Receiver<()>,
    mut on_log: F,
) -> Result<Option<i32>, std::io::Error>
where
    F: FnMut(String) + Send,
{
    let mut cmd = Command::new(java_path);
    cmd.current_dir(server_dir)
        .arg(format!("-Xmx{}m", memory_mb.clamp(512, 65536)))
        .arg("-jar")
        .arg("server.jar")
        .arg("nogui")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take();
    let (tx, mut rx) = mpsc::channel::<String>(512);

    let stdout_task = child.stdout.take().map(|stdout| {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(anonymize_log(&line)).await.is_err() {
                    break;
                }
            }
        })
    });
    let stderr_task = child.stderr.take().map(|stderr| {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(anonymize_log(&line)).await.is_err() {
                    break;
                }
            }
        })
    });
    drop(tx);

    let mut stop_closed = false;
    let mut kill_closed = false;
    let status = loop {
        tokio::select! {
            maybe_line = rx.recv() => {
                match maybe_line {
                    Some(line) => on_log(line),
                    None => break child.wait().await?,
                }
            }
            maybe_cmd = cmd_rx.recv() => {
                if let Some(raw) = maybe_cmd
                    && let Some(ref mut si) = stdin
                {
                    let clean = raw.replace(['\r', '\n', '\0'], "");
                    let _ = si.write_all(format!("{clean}\n").as_bytes()).await;
                    let _ = si.flush().await;
                }
            }
            stop_res = &mut stop_rx, if !stop_closed => {
                if stop_res.is_ok() {
                    if let Some(ref mut si) = stdin {
                        let _ = si.write_all(b"stop\n").await;
                        let _ = si.flush().await;
                    }
                    let waited = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait()).await;
                    match waited {
                        Ok(res) => break res?,
                        Err(_) => {
                            let _ = child.kill().await;
                            break child.wait().await?;
                        }
                    }
                }
                stop_closed = true;
            }
            kill_res = &mut kill_rx, if !kill_closed => {
                if kill_res.is_ok() {
                    let _ = child.kill().await;
                    break child.wait().await?;
                }
                kill_closed = true;
            }
        }
    };

    if let Some(t) = stdout_task {
        let _ = t.await;
    }
    if let Some(t) = stderr_task {
        let _ = t.await;
    }
    Ok(status.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backs_up_server_world_and_lists_backups() {
        let root = std::env::temp_dir().join(format!("prismfork_srv_{}", Uuid::new_v4()));
        std::fs::create_dir_all(root.join("world")).unwrap();
        std::fs::write(root.join("world/level.dat"), b"dummy").unwrap();
        let out = backup_server_worlds(&root, 1700000000).unwrap();
        assert!(out.is_file());
        let list = list_server_backups(&root);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].file_name, "backup-1700000000.zip");
        let _ = std::fs::remove_dir_all(&root);
    }
}
