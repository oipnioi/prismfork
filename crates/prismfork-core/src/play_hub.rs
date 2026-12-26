// SPDX-License-Identifier: GPL-3.0-only
//! Async Play Hub scanner for Minecraft Java singleplayer worlds (`saves/`)
//! and multiplayer server lists (`servers.dat`, uncompressed NBT).

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredWorld {
    pub instance_id: String,
    pub instance_name: String,
    pub folder_name: String,
    pub path: String,
    pub last_modified_secs: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredServerEntry {
    pub instance_id: String,
    pub instance_name: String,
    pub name: String,
    pub ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayHubSnapshot {
    pub worlds: Vec<DiscoveredWorld>,
    pub servers: Vec<DiscoveredServerEntry>,
}

/// Scans a single `saves/` directory asynchronously for worlds containing `level.dat`.
pub async fn scan_worlds(saves_dir: &Path) -> Vec<DiscoveredWorld> {
    scan_worlds_for_instance("", "", saves_dir).await
}

pub async fn scan_worlds_for_instance(
    instance_id: &str,
    instance_name: &str,
    saves_dir: &Path,
) -> Vec<DiscoveredWorld> {
    let mut entries = match tokio::fs::read_dir(saves_dir).await {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };

    let mut worlds = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let level_dat = path.join("level.dat");
        if tokio::fs::metadata(&level_dat).await.is_err() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        let last_modified_secs = tokio::fs::metadata(&level_dat)
            .await
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);

        worlds.push(DiscoveredWorld {
            instance_id: instance_id.to_string(),
            instance_name: instance_name.to_string(),
            folder_name,
            path: path.to_string_lossy().to_string(),
            last_modified_secs,
        });
    }

    worlds.sort_by_key(|w| std::cmp::Reverse(w.last_modified_secs));
    worlds
}

struct NbtCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> NbtCursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u16(&mut self) -> Option<u16> {
        let slice = self.buf.get(self.pos..self.pos + 2)?;
        self.pos += 2;
        Some(u16::from_be_bytes([slice[0], slice[1]]))
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.buf.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    fn read_string(&mut self) -> Option<String> {
        let len = self.read_u16()? as usize;
        let slice = self.buf.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(String::from_utf8_lossy(slice).to_string())
    }

    fn skip(&mut self, n: usize) -> Option<()> {
        let end = self.pos.checked_add(n)?;
        if end > self.buf.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }

    fn skip_payload(&mut self, tag: u8, depth: u8) -> Option<()> {
        if depth > 16 {
            return None;
        }
        match tag {
            0 => Some(()),
            1 => self.skip(1),
            2 => self.skip(2),
            3 | 5 => self.skip(4),
            4 | 6 => self.skip(8),
            7 => {
                let len = self.read_i32()?;
                if len < 0 {
                    return None;
                }
                self.skip(len as usize)
            }
            8 => {
                let len = self.read_u16()? as usize;
                self.skip(len)
            }
            9 => {
                let elem_tag = self.read_u8()?;
                let len = self.read_i32()?;
                if len < 0 {
                    return None;
                }
                for _ in 0..len {
                    self.skip_payload(elem_tag, depth + 1)?;
                }
                Some(())
            }
            10 => loop {
                let child_tag = self.read_u8()?;
                if child_tag == 0 {
                    return Some(());
                }
                let _ = self.read_string()?;
                self.skip_payload(child_tag, depth + 1)?;
            },
            11 => {
                let len = self.read_i32()?;
                if len < 0 {
                    return None;
                }
                self.skip((len as usize).checked_mul(4)?)
            }
            12 => {
                let len = self.read_i32()?;
                if len < 0 {
                    return None;
                }
                self.skip((len as usize).checked_mul(8)?)
            }
            _ => None,
        }
    }
}

/// Parses Minecraft's uncompressed NBT `servers.dat` into `(name, ip)` pairs.
pub fn parse_servers_dat(bytes: &[u8]) -> Vec<(String, String)> {
    let mut cur = NbtCursor::new(bytes);
    if cur.read_u8() != Some(10) {
        return Vec::new();
    }
    if cur.read_string().is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    while let Some(tag) = cur.read_u8() {
        if tag == 0 {
            break;
        }
        let Some(field) = cur.read_string() else {
            break;
        };
        if field == "servers" && tag == 9 {
            let Some(elem_tag) = cur.read_u8() else {
                break;
            };
            let Some(count) = cur.read_i32() else {
                break;
            };
            if elem_tag != 10 || count <= 0 {
                break;
            }
            for _ in 0..count.min(200) {
                let mut name = String::new();
                let mut ip = String::new();
                loop {
                    let Some(ctag) = cur.read_u8() else {
                        return out;
                    };
                    if ctag == 0 {
                        break;
                    }
                    let Some(cname) = cur.read_string() else {
                        return out;
                    };
                    if ctag == 8 && cname == "name" {
                        let Some(v) = cur.read_string() else {
                            return out;
                        };
                        name = v;
                    } else if ctag == 8 && cname == "ip" {
                        let Some(v) = cur.read_string() else {
                            return out;
                        };
                        ip = v;
                    } else if cur.skip_payload(ctag, 1).is_none() {
                        return out;
                    }
                }
                if !ip.trim().is_empty() {
                    let display = if name.trim().is_empty() {
                        ip.clone()
                    } else {
                        name
                    };
                    out.push((display, ip));
                }
            }
        } else if cur.skip_payload(tag, 1).is_none() {
            break;
        }
    }
    out
}

/// Writes Minecraft's uncompressed NBT `servers.dat` from `(name, ip)` pairs.
pub fn write_servers_dat(path: &Path, entries: &[(String, String)]) -> Result<(), String> {
    fn write_nbt_str(buf: &mut Vec<u8>, s: &str) {
        let bytes = s.as_bytes();
        let len = bytes.len().min(u16::MAX as usize);
        buf.extend_from_slice(&(len as u16).to_be_bytes());
        buf.extend_from_slice(&bytes[..len]);
    }
    let mut buf = vec![10]; // root compound
    write_nbt_str(&mut buf, "");
    buf.push(9); // list tag
    write_nbt_str(&mut buf, "servers");
    buf.push(10); // compound element
    buf.extend_from_slice(&(entries.len() as i32).to_be_bytes());
    for (name, ip) in entries {
        buf.push(8);
        write_nbt_str(&mut buf, "name");
        write_nbt_str(&mut buf, name);
        buf.push(8);
        write_nbt_str(&mut buf, "ip");
        write_nbt_str(&mut buf, ip);
        buf.push(0); // end compound
    }
    buf.push(0); // end root compound
    let tmp = path.with_extension("dat.tmp");
    std::fs::write(&tmp, &buf).map_err(|e| format!("Failed to write servers.dat: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Failed to commit servers.dat: {e}"))?;
    Ok(())
}

pub async fn scan_all_instances(instances: &[(String, String, std::path::PathBuf)]) -> PlayHubSnapshot {
    let mut worlds = Vec::new();
    let mut servers = Vec::new();
    for (id, name, dir) in instances {
        worlds.extend(scan_worlds_for_instance(id, name, &dir.join("saves")).await);
        let servers_dat = dir.join("servers.dat");
        if let Ok(bytes) = tokio::fs::read(&servers_dat).await {
            for (srv_name, ip) in parse_servers_dat(&bytes) {
                servers.push(DiscoveredServerEntry {
                    instance_id: id.clone(),
                    instance_name: name.clone(),
                    name: srv_name,
                    ip,
                });
            }
        }
    }
    worlds.sort_by_key(|w| std::cmp::Reverse(w.last_modified_secs));
    PlayHubSnapshot { worlds, servers }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_nbt_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u16).to_be_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    #[tokio::test]
    async fn returns_empty_for_missing_saves_dir() {
        let missing = Path::new("definitely_nonexistent_prismfork_saves_dir");
        assert!(scan_worlds(missing).await.is_empty());
    }

    #[test]
    fn parses_servers_dat_nbt() {
        let mut buf = Vec::new();
        buf.push(10); // root compound
        push_nbt_str(&mut buf, "");
        buf.push(9); // list tag
        push_nbt_str(&mut buf, "servers");
        buf.push(10); // compound element
        buf.extend_from_slice(&1i32.to_be_bytes());
        buf.push(8);
        push_nbt_str(&mut buf, "name");
        push_nbt_str(&mut buf, "Local Test");
        buf.push(8);
        push_nbt_str(&mut buf, "ip");
        push_nbt_str(&mut buf, "127.0.0.1:25565");
        buf.push(1); // extra byte tag ignored safely
        push_nbt_str(&mut buf, "acceptTextures");
        buf.push(1);
        buf.push(0); // end entry compound
        buf.push(0); // end root compound

        let parsed = parse_servers_dat(&buf);
        assert_eq!(parsed, vec![("Local Test".to_string(), "127.0.0.1:25565".to_string())]);
    }
}
