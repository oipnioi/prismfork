use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::PfByteBuffer;

const RELEASE_FAMILY: &str = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
const PREVIEW_FAMILY: &str = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";
const STORE_FAMILY_ALIAS: &str = "Microsoft.MinecraftWindowsStore_8wekyb3d8bbwe";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ParsedBedrockEntry {
    pub version: String,
    pub channel: String,
    pub package_family_name: String,
    pub download_urls: Vec<String>,
    pub md5: String,
    pub update_id: String,
    pub timestamp: i64,
    pub is_gdk: bool,
    pub is_uwp: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct WinrtScannedPackage {
    pub family_name: String,
    pub full_name: String,
    pub install_location: String,
    pub dev_mode: bool,
    pub version: String,
}

pub fn strip_channel_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    for prefix in ["Release ", "Preview ", "Beta "] {
        if trimmed.len() >= prefix.len() && trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
            return trimmed[prefix.len()..].trim();
        }
    }
    trimmed
}

pub fn parse_numeric_version(raw: &str, unpack_threshold: i32) -> Option<(i32, i32, i32, i32)> {
    let parts: Vec<&str> = raw.trim().split('.').filter(|s| !s.is_empty()).collect();
    if parts.len() < 3 || parts.len() > 4 {
        return None;
    }
    let major: i32 = parts[0].parse().ok()?;
    let minor: i32 = parts[1].parse().ok()?;
    let mut patch: i32 = parts[2].parse().ok()?;
    let mut rev: i32 = if parts.len() == 4 { parts[3].parse().ok()? } else { 0 };
    if major < 0 || minor < 0 || patch < 0 || rev < 0 {
        return None;
    }
    if unpack_threshold >= 0 && rev == 0 && patch >= unpack_threshold {
        rev = patch % 100;
        patch /= 100;
    }
    Some((major, minor, patch, rev))
}

pub fn canonical_version_key(version: &str, channel: &str) -> String {
    let stripped = strip_channel_prefix(version);
    let ver_key = match parse_numeric_version(stripped, 1000) {
        Some((maj, min, pat, rev)) => format!("{maj}.{min}.{pat}.{rev}"),
        None => stripped.to_lowercase(),
    };
    format!("{}:{}", channel.trim().to_lowercase(), ver_key)
}

fn normalize_urls(urls_val: Option<&Value>, url_val: Option<&Value>) -> Vec<String> {
    let mut raw_urls = Vec::new();
    if let Some(Value::Array(arr)) = urls_val {
        for v in arr {
            if let Some(s) = v.as_str() {
                raw_urls.push(s.trim().to_string());
            }
        }
    }
    if raw_urls.is_empty() {
        if let Some(Value::String(s)) = url_val {
            raw_urls.push(s.trim().to_string());
        }
    }

    let mut seen = HashSet::new();
    let mut https_urls = Vec::new();
    let mut http_urls = Vec::new();
    for u in raw_urls {
        let lower = u.to_ascii_lowercase();
        if (!lower.starts_with("https://") && !lower.starts_with("http://")) || !seen.insert(u.clone()) {
            continue;
        }
        if lower.starts_with("https://") {
            https_urls.push(u);
        } else {
            http_urls.push(u);
        }
    }
    https_urls.extend(http_urls);
    https_urls
}

pub fn parse_gdk_catalog_json(json: &[u8]) -> Vec<ParsedBedrockEntry> {
    let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let channels = [
        ("releaseVersions", "Release", RELEASE_FAMILY),
        ("previewVersions", "Preview", PREVIEW_FAMILY),
    ];
    for (field, channel, family) in channels {
        let Some(Value::Array(arr)) = root.get(field) else {
            continue;
        };
        for item in arr {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let ver = strip_channel_prefix(obj.get("version").and_then(|v| v.as_str()).unwrap_or(""));
            if ver.is_empty() {
                continue;
            }
            let urls = normalize_urls(obj.get("urls"), obj.get("url"));
            if urls.is_empty() {
                continue;
            }
            let md5 = obj
                .get("md5")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let timestamp = obj.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
            out.push(ParsedBedrockEntry {
                version: ver.to_string(),
                channel: channel.to_string(),
                package_family_name: family.to_string(),
                download_urls: urls,
                md5,
                update_id: String::new(),
                timestamp,
                is_gdk: true,
                is_uwp: false,
            });
        }
    }
    out
}

fn is_valid_uwp_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return false;
    }
    parts.iter().all(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn normalize_uuid(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('{').trim_end_matches('}');
    if s.len() != 36 {
        return None;
    }
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return None;
            }
        } else if !b.is_ascii_hexdigit() {
            return None;
        }
    }
    Some(s.to_ascii_lowercase())
}

pub fn parse_uwp_catalog_json(json: &[u8]) -> Vec<ParsedBedrockEntry> {
    let Ok(Value::Array(rows)) = serde_json::from_slice::<Value>(json) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(rows.len());
    let mut seen = HashSet::new();

    for row in rows {
        let Some(arr) = row.as_array() else {
            continue;
        };
        if arr.len() != 3 {
            continue;
        }
        let (Some(ver_raw), Some(id_raw), Some(kind_val)) = (arr[0].as_str(), arr[1].as_str(), arr[2].as_i64()) else {
            continue;
        };
        let ver = ver_raw.trim();
        let Some(uuid) = normalize_uuid(id_raw) else {
            continue;
        };
        if !is_valid_uwp_version(ver) || !(0..=2).contains(&kind_val) {
            continue;
        }
        let channel = match kind_val {
            1 => "Beta",
            2 => "Preview",
            _ => "Release",
        };
        let dedup_key = format!("{}:{}", channel.to_ascii_lowercase(), ver);
        if !seen.insert(dedup_key) {
            continue;
        }
        let family = if kind_val == 2 { PREVIEW_FAMILY } else { RELEASE_FAMILY };
        out.push(ParsedBedrockEntry {
            version: ver.to_string(),
            channel: channel.to_string(),
            package_family_name: family.to_string(),
            download_urls: Vec::new(),
            md5: String::new(),
            update_id: uuid,
            timestamp: 0,
            is_gdk: false,
            is_uwp: true,
        });
    }
    out
}

#[cfg(windows)]
fn is_supported_family(family: &str) -> bool {
    family.eq_ignore_ascii_case(RELEASE_FAMILY)
        || family.eq_ignore_ascii_case(PREVIEW_FAMILY)
        || family.eq_ignore_ascii_case(STORE_FAMILY_ALIAS)
}

#[cfg(windows)]
pub fn scan_winrt_packages() -> Vec<WinrtScannedPackage> {
    use windows::Management::Deployment::PackageManager;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    let mut out = Vec::new();
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let did_init = hr.is_ok();

    if let Ok(pm) = PackageManager::new() {
        if let Ok(pkgs) = pm.FindPackagesByUserSecurityId(&windows::core::HSTRING::new()) {
            for pkg in pkgs {
                let Ok(id) = pkg.Id() else {
                    continue;
                };
                let family_name = id.FamilyName().map(|s| s.to_string_lossy()).unwrap_or_default();
                if !is_supported_family(&family_name) {
                    continue;
                }
                let mut install_location = pkg.InstalledPath().map(|s| s.to_string_lossy()).unwrap_or_default();
                if install_location.is_empty() {
                    install_location = pkg.EffectivePath().map(|s| s.to_string_lossy()).unwrap_or_default();
                }
                if install_location.is_empty() {
                    if let Ok(loc) = pkg.InstalledLocation() {
                        install_location = loc.Path().map(|s| s.to_string_lossy()).unwrap_or_default();
                    }
                }
                let full_name = id.FullName().map(|s| s.to_string_lossy()).unwrap_or_default();
                let dev_mode = pkg.IsDevelopmentMode().unwrap_or(false);
                let version = id
                    .Version()
                    .map(|v| format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision))
                    .unwrap_or_default();
                out.push(WinrtScannedPackage {
                    family_name,
                    full_name,
                    install_location,
                    dev_mode,
                    version,
                });
            }
        }
    }

    if did_init {
        unsafe { CoUninitialize() };
    }
    out
}

#[cfg(not(windows))]
pub fn scan_winrt_packages() -> Vec<WinrtScannedPackage> {
    Vec::new()
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_canonical_version_key(
    version: *const u8,
    version_len: usize,
    channel: *const u8,
    channel_len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (version.is_null() && version_len > 0) || (channel.is_null() && channel_len > 0) {
        return false;
    }
    let v_slice = if version_len == 0 { &[] } else { std::slice::from_raw_parts(version, version_len) };
    let c_slice = if channel_len == 0 { &[] } else { std::slice::from_raw_parts(channel, channel_len) };
    let key = canonical_version_key(&String::from_utf8_lossy(v_slice), &String::from_utf8_lossy(c_slice));
    *out = PfByteBuffer::from_vec(key.into_bytes());
    true
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_gdk_catalog(json: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (json.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
    let parsed = parse_gdk_catalog_json(slice);
    let Ok(bytes) = serde_json::to_vec(&parsed) else {
        return false;
    };
    *out = PfByteBuffer::from_vec(bytes);
    true
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_uwp_catalog(json: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (json.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
    let parsed = parse_uwp_catalog_json(slice);
    let Ok(bytes) = serde_json::to_vec(&parsed) else {
        return false;
    };
    *out = PfByteBuffer::from_vec(bytes);
    true
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_scan_winrt_packages(out: *mut PfByteBuffer) -> bool {
    if out.is_null() {
        return false;
    }
    let pkgs = scan_winrt_packages();
    let Ok(bytes) = serde_json::to_vec(&pkgs) else {
        return false;
    };
    *out = PfByteBuffer::from_vec(bytes);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_canonical_version_key() {
        assert_eq!(canonical_version_key("Release 1.26.1301.0", "Release"), "release:1.26.13.1");
        assert_eq!(canonical_version_key("1.26.13.01", "Release"), "release:1.26.13.1");
    }

    #[test]
    fn test_parse_gdk_and_uwp_catalog() {
        let gdk = br#"{"releaseVersions":[{"version":"Release 1.26.13.01","urls":["http://a.cn/x.msixvc","https://a.com/x.msixvc"],"md5":"ABCD"}]}"#;
        let parsed_gdk = parse_gdk_catalog_json(gdk);
        assert_eq!(parsed_gdk.len(), 1);
        assert_eq!(parsed_gdk[0].download_urls[0], "https://a.com/x.msixvc");
        assert_eq!(parsed_gdk[0].md5, "abcd");

        let uwp = br#"[["1.21.50.0","11111111-2222-3333-4444-555555555555",0]]"#;
        let parsed_uwp = parse_uwp_catalog_json(uwp);
        assert_eq!(parsed_uwp.len(), 1);
        assert_eq!(parsed_uwp[0].channel, "Release");
    }
}
