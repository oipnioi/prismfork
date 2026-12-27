// SPDX-License-Identifier: GPL-3.0-only
//! Async metadata fetching (Mojang version manifest, Fabric, Quilt) over HTTPS.

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::path::Path;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime};

pub const MOJANG_MANIFEST_URL: &str =
    "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
pub const FABRIC_LOADER_URL: &str = "https://meta.fabricmc.net/v2/versions/loader";
pub const QUILT_LOADER_URL: &str = "https://meta.quiltmc.org/v3/versions/loader";
const MANIFEST_CACHE_TTL_SECS: u64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MojangManifest {
    pub latest: MojangLatest,
    pub versions: Vec<MojangVersionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MojangLatest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MojangVersionSummary {
    pub id: String,
    #[serde(alias = "type")]
    pub version_type: String,
    pub url: String,
    pub release_time: String,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    pub kind: String,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

type ClientCache = RwLock<Option<(Option<ProxyConfig>, reqwest::Client)>>;
static HTTP_CLIENT: OnceLock<ClientCache> = OnceLock::new();

fn client_cache() -> &'static ClientCache {
    HTTP_CLIENT.get_or_init(|| RwLock::new(None))
}

fn build_proxy_url(cfg: &ProxyConfig) -> Result<Option<String>, String> {
    let kind = cfg.kind.trim().to_ascii_lowercase();
    if kind.is_empty() || kind == "none" {
        return Ok(None);
    }
    if kind == "socks5" || kind == "socks5h" {
        return Err(
            "SOCKS5 proxy support is not enabled in this build (reqwest 'socks' feature is disabled)."
                .to_string(),
        );
    }
    if kind != "http" && kind != "https" {
        return Err(format!(
            "Unsupported proxy type '{kind}'. Expected 'none', 'http', or 'https'."
        ));
    }

    let host = cfg.host.trim();
    if host.is_empty()
        || host.contains('\0')
        || host.chars().any(char::is_whitespace)
        || host.contains('/')
        || host.contains('\\')
        || host.contains('?')
        || host.contains('#')
        || host.contains('@')
    {
        return Err("Invalid proxy host.".to_string());
    }
    if cfg.port == 0 {
        return Err("Invalid proxy port: must be between 1 and 65535.".to_string());
    }
    if cfg.username.as_deref().is_some_and(|u| u.contains('\0'))
        || cfg.password.as_deref().is_some_and(|p| p.contains('\0'))
    {
        return Err("Proxy credentials must not contain null bytes.".to_string());
    }

    let formatted_host = if host.contains(':') && !host.starts_with('[') && !host.ends_with(']') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    Ok(Some(format!("{kind}://{formatted_host}:{}", cfg.port)))
}

fn build_client(cfg: Option<&ProxyConfig>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(16)
        .user_agent(concat!("PrismFork/", env!("CARGO_PKG_VERSION")));

    if let Some(proxy_cfg) = cfg
        && let Some(url) = build_proxy_url(proxy_cfg)?
    {
        let mut proxy = reqwest::Proxy::all(&url)
            .map_err(|e| format!("Failed to configure proxy: {e}"))?;
        if let Some(user) = proxy_cfg.username.as_deref().filter(|s| !s.is_empty()) {
            proxy = proxy.basic_auth(user, proxy_cfg.password.as_deref().unwrap_or(""));
        }
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

pub fn set_global_proxy(cfg: Option<ProxyConfig>) -> Result<(), String> {
    let client = build_client(cfg.as_ref())?;
    let mut guard = client_cache()
        .write()
        .map_err(|_| "HTTP client lock poisoned.".to_string())?;
    *guard = Some((cfg, client));
    Ok(())
}

pub fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    if let Ok(guard) = client_cache().read()
        && let Some((_, client)) = guard.as_ref()
    {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(16)
        .user_agent(concat!("PrismFork/", env!("CARGO_PKG_VERSION")))
        .build()?;
    if let Ok(mut guard) = client_cache().write() {
        if let Some((_, existing)) = guard.as_ref() {
            return Ok(existing.clone());
        }
        *guard = Some((None, client.clone()));
    }
    Ok(client)
}

fn filter_manifest(
    manifest: MojangManifest,
    include_snapshots: bool,
) -> Vec<MojangVersionSummary> {
    manifest
        .versions
        .into_iter()
        .filter(|v| include_snapshots || v.version_type == "release")
        .collect()
}

pub async fn fetch_mojang_versions(
    include_snapshots: bool,
) -> Result<Vec<MojangVersionSummary>, reqwest::Error> {
    let client = http_client()?;
    let manifest: MojangManifest = client
        .get(MOJANG_MANIFEST_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(filter_manifest(manifest, include_snapshots))
}

/// Fetches the Mojang manifest with a Modrinth-style disk cache (1h TTL) and
/// stale-cache offline fallback so the Create/Download dialog opens instantaneously.
pub async fn fetch_mojang_versions_cached(
    meta_root: &Path,
    include_snapshots: bool,
    force_refresh: bool,
) -> Result<Vec<MojangVersionSummary>, String> {
    let cache_path = meta_root.join("version_manifest_v2.json");
    let cached_manifest: Option<(MojangManifest, bool)> = tokio::fs::read(&cache_path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<MojangManifest>(&bytes).ok())
        .map(|parsed| {
            let is_fresh = std::fs::metadata(&cache_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
                .is_some_and(|age| age.as_secs() < MANIFEST_CACHE_TTL_SECS);
            (parsed, is_fresh)
        });

    let stale_manifest = match cached_manifest {
        Some((manifest, true)) if !force_refresh => {
            return Ok(filter_manifest(manifest, include_snapshots));
        }
        Some((manifest, _)) => Some(manifest),
        None => None,
    };

    let fetched = async {
        let client = http_client().map_err(|e| e.to_string())?;
        let bytes = client
            .get(MOJANG_MANIFEST_URL)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .bytes()
            .await
            .map_err(|e| e.to_string())?;
        let manifest: MojangManifest =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let _ = tokio::fs::create_dir_all(meta_root).await;
        let tmp_path = cache_path.with_extension("json.tmp");
        if tokio::fs::write(&tmp_path, &bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp_path, &cache_path).await;
        }
        Ok::<MojangManifest, String>(manifest)
    }
    .await;

    match fetched {
        Ok(manifest) => Ok(filter_manifest(manifest, include_snapshots)),
        Err(err) => {
            if let Some(stale) = stale_manifest {
                Ok(filter_manifest(stale, include_snapshots))
            } else {
                Err(err)
            }
        }
    }
}

pub fn verify_sha1_hex(bytes: &[u8], expected_hex: &str) -> bool {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> bool {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_sha1_and_sha256() {
        assert!(verify_sha1_hex(
            b"prismfork",
            "d4250ba6f5a430011bc72a48d6f820cdd0ef91a0"
        ));
        assert!(!verify_sha1_hex(b"prismfork", "0000"));
        let mut h = Sha256::new();
        h.update(b"prismfork");
        let expected = hex::encode(h.finalize());
        assert!(verify_sha256_hex(b"prismfork", &expected));
        assert!(!verify_sha256_hex(b"prismfork", "0000"));
    }

    #[test]
    fn deserializes_mojang_type_and_serializes_version_type() {
        let raw = r#"{"id":"26.4.1","type":"release","url":"https://example.com/26.4.1.json","releaseTime":"2026-12-17T14:36:40+00:00","sha1":null}"#;
        let parsed: MojangVersionSummary = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.version_type, "release");
        let out = serde_json::to_value(&parsed).unwrap();
        assert_eq!(out.get("versionType").and_then(|v| v.as_str()), Some("release"));
    }

    #[test]
    fn validates_proxy_urls_without_leaking_password() {
        let none = ProxyConfig {
            kind: "none".to_string(),
            host: String::new(),
            port: 0,
            username: None,
            password: None,
        };
        assert_eq!(build_proxy_url(&none).unwrap(), None);

        let http = ProxyConfig {
            kind: "HTTP".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            username: Some("alice".to_string()),
            password: Some("super-secret".to_string()),
        };
        assert_eq!(
            build_proxy_url(&http).unwrap(),
            Some("http://127.0.0.1:8080".to_string())
        );

        let ipv6 = ProxyConfig {
            kind: "https".to_string(),
            host: "::1".to_string(),
            port: 8443,
            username: None,
            password: None,
        };
        assert_eq!(
            build_proxy_url(&ipv6).unwrap(),
            Some("https://[::1]:8443".to_string())
        );

        let socks = ProxyConfig {
            kind: "socks5".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1080,
            username: None,
            password: Some("top-secret".to_string()),
        };
        let err = build_proxy_url(&socks).unwrap_err();
        assert!(err.to_ascii_lowercase().contains("socks5"));
        assert!(!err.contains("top-secret"));

        let bad_host = ProxyConfig {
            kind: "http".to_string(),
            host: "bad host/path".to_string(),
            port: 8080,
            username: None,
            password: Some("top-secret".to_string()),
        };
        let err = build_proxy_url(&bad_host).unwrap_err();
        assert!(!err.contains("top-secret"));

        let zero_port = ProxyConfig {
            kind: "http".to_string(),
            host: "127.0.0.1".to_string(),
            port: 0,
            username: None,
            password: None,
        };
        assert!(build_proxy_url(&zero_port).is_err());

        let null_pw = ProxyConfig {
            kind: "http".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            username: Some("alice".to_string()),
            password: Some("bad\0secret".to_string()),
        };
        let err = build_proxy_url(&null_pw).unwrap_err();
        assert!(!err.contains("bad\0secret"));
    }
}
