use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::PfByteBuffer;

const RELEASE_FAMILY: &str = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
const PREVIEW_FAMILY: &str = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";
#[cfg(windows)]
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

fn normalize_urls(urls_val: Option<&Value>, url_val: Option<&Value>, allow_http: bool) -> Vec<String> {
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
        let is_https = lower.starts_with("https://");
        let is_http = lower.starts_with("http://");
        if (!is_https && !(allow_http && is_http)) || !seen.insert(u.clone()) {
            continue;
        }
        if is_https {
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
            let urls = normalize_urls(obj.get("urls"), obj.get("url"), false);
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

fn is_minecraft_exe_name(raw: &str) -> bool {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    base.eq_ignore_ascii_case("Minecraft.Windows.exe") || base.eq_ignore_ascii_case("Minecraft.Win10.DX11.exe")
}

fn extract_xml_attr<'a>(tag_body: &'a str, attr_name: &str) -> Option<&'a str> {
    let mut i = 0;
    let bytes = tag_body.as_bytes();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let name = &tag_body[name_start..i];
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
        let val = &tag_body[val_start..i];
        if i < bytes.len() {
            i += 1;
        }
        if name == attr_name {
            return Some(val);
        }
    }
    None
}

pub fn parse_manifest_app_id(xml: &str) -> Result<String, String> {
    if xml.trim().is_empty() {
        return Err("AppxManifest.xml is empty.".to_string());
    }
    let mut fallback_id = String::new();
    let mut pos = 0;
    while pos < xml.len() {
        let next_comment = xml[pos..].find("<!--");
        let next_app = xml[pos..].find("<Application");
        let Some(rel) = next_app else { break };
        if let Some(c_rel) = next_comment {
            if c_rel < rel {
                let c_start = pos + c_rel + 4;
                let Some(c_end) = xml[c_start..].find("-->") else { break };
                pos = c_start + c_end + 3;
                continue;
            }
        }
        let tag_start = pos + rel + "<Application".len();
        let next_ch = xml.as_bytes().get(tag_start).copied().unwrap_or(b' ');
        if !next_ch.is_ascii_whitespace() && next_ch != b'>' && next_ch != b'/' {
            pos = tag_start;
            continue;
        }
        let Some(end_rel) = xml[tag_start..].find('>') else {
            return Err("Failed to parse AppxManifest.xml: unclosed <Application> tag.".to_string());
        };
        let attrs = &xml[tag_start..tag_start + end_rel];
        pos = tag_start + end_rel + 1;

        let id = extract_xml_attr(attrs, "Id").unwrap_or("").trim();
        if id.is_empty() || id.contains('!') || id.contains('\\') || id.contains('/') {
            continue;
        }
        let exe = extract_xml_attr(attrs, "Executable").unwrap_or("").trim();
        if !exe.is_empty() && is_minecraft_exe_name(exe) {
            return Ok(id.to_string());
        }
        if fallback_id.is_empty() {
            fallback_id = id.to_string();
        }
    }
    if fallback_id.is_empty() {
        return Err("No valid <Application Id=\"...\"> found in AppxManifest.xml.".to_string());
    }
    Ok(fallback_id)
}

#[cfg(windows)]
fn canonical_win_path(path: &str) -> String {
    let mut p = path.trim().replace('\\', "/");
    if let Some(stripped) = p.strip_prefix("//?/") {
        p = stripped.to_string();
    }
    while p.ends_with('/') {
        p.pop();
    }
    p.to_ascii_lowercase()
}

#[cfg(windows)]
pub fn find_running_game_pids(install_location: &str) -> Vec<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut pids = Vec::new();
    let clean_dir = canonical_win_path(install_location);
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return pids;
    };

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            let nul = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let exe_name = String::from_utf16_lossy(&entry.szExeFile[..nul]);
            if is_minecraft_exe_name(&exe_name) {
                if clean_dir.is_empty() {
                    pids.push(entry.th32ProcessID);
                } else if let Ok(proc) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) } {
                    let mut buf = [0u16; 1024];
                    let mut size = buf.len() as u32;
                    if unsafe { QueryFullProcessImageNameW(proc, PROCESS_NAME_FORMAT(0), windows::core::PWSTR(buf.as_mut_ptr()), &mut size) }.is_ok()
                        && size > 0
                    {
                        let full = canonical_win_path(&String::from_utf16_lossy(&buf[..size as usize]));
                        if full.starts_with(&(clean_dir.clone() + "/")) {
                            pids.push(entry.th32ProcessID);
                        }
                    }
                    unsafe { let _ = CloseHandle(proc); }
                }
            }
            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe { let _ = CloseHandle(snapshot); }
    pids
}

#[cfg(not(windows))]
pub fn find_running_game_pids(_install_location: &str) -> Vec<u32> {
    Vec::new()
}

#[cfg(windows)]
pub fn activate_by_aumid(aumid: &str, args: &str) -> Result<u32, String> {
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::Com::{
        CoAllowSetForegroundWindow, CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{ApplicationActivationManager, IApplicationActivationManager, AO_NONE};

    if aumid.trim().is_empty() {
        return Err("Cannot activate Bedrock with an empty AUMID.".to_string());
    }

    let hr_init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let should_uninit = hr_init.is_ok();
    if hr_init.is_err() && hr_init != RPC_E_CHANGED_MODE {
        return Err(format!("CoInitializeEx failed: 0x{:08X}", hr_init.0 as u32));
    }

    let res = (|| -> Result<u32, String> {
        let manager: IApplicationActivationManager =
            unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) }
                .map_err(|e| format!("CoCreateInstance(ApplicationActivationManager) failed: {}", e.message()))?;
        let _ = unsafe { CoAllowSetForegroundWindow(&manager, None) };
        let aumid_w = windows::core::HSTRING::from(aumid);
        let args_w = windows::core::HSTRING::from(args);
        let args_ptr = if args.is_empty() {
            windows::core::PCWSTR::null()
        } else {
            windows::core::PCWSTR(args_w.as_ptr())
        };
        unsafe { manager.ActivateApplication(&aumid_w, args_ptr, AO_NONE) }
            .map_err(|e| format!("ActivateApplication({}) failed: {}", aumid, e.message()))
    })();

    if should_uninit {
        unsafe { CoUninitialize() };
    }
    res
}

#[cfg(not(windows))]
pub fn activate_by_aumid(_aumid: &str, _args: &str) -> Result<u32, String> {
    Err("Bedrock COM activation is only supported on Windows.".to_string())
}

#[cfg(windows)]
fn query_aumid_body(family: &str) -> String {
    use windows::Management::Deployment::PackageManager;
    let mut result = String::new();
    if let Ok(pm) = PackageManager::new() {
        if let Ok(pkgs) = pm.FindPackagesByUserSecurityId(&windows::core::HSTRING::new()) {
            for pkg in pkgs {
                let Ok(id) = pkg.Id() else {
                    continue;
                };
                let fam = id.FamilyName().map(|s| s.to_string_lossy()).unwrap_or_default();
                if !fam.eq_ignore_ascii_case(family.trim()) {
                    continue;
                }
                if let Ok(op) = pkg.GetAppListEntriesAsync() {
                    if let Ok(entries) = op.get() {
                        for entry in entries {
                            if let Ok(aumid) = entry.AppUserModelId() {
                                let s = aumid.to_string_lossy();
                                if !s.is_empty() {
                                    result = s;
                                    break;
                                }
                            }
                        }
                    }
                }
                if !result.is_empty() {
                    break;
                }
            }
        }
    }
    result
}

#[cfg(windows)]
pub fn query_aumid_by_family(family: &str) -> String {
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    if family.trim().is_empty() {
        return String::new();
    }
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if hr == RPC_E_CHANGED_MODE {
        let fam_owned = family.to_string();
        return std::thread::spawn(move || {
            let hr_w = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let did_w = hr_w.is_ok();
            let res = query_aumid_body(&fam_owned);
            if did_w {
                unsafe { CoUninitialize() };
            }
            res
        })
        .join()
        .unwrap_or_default();
    }
    let did_init = hr.is_ok();
    let result = query_aumid_body(family);
    if did_init {
        unsafe { CoUninitialize() };
    }
    result
}

#[cfg(not(windows))]
pub fn query_aumid_by_family(_family: &str) -> String {
    String::new()
}

fn escape_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_xml_text(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn base64_decoded_len(raw: &str) -> Option<usize> {
    let mut clean_len = 0usize;
    let mut pad = 0usize;
    for b in raw.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            pad += 1;
            clean_len += 1;
        } else if pad > 0 {
            return None;
        } else if b.is_ascii_alphanumeric() || b == b'+' || b == b'/' {
            clean_len += 1;
        } else {
            return None;
        }
    }
    if clean_len == 0 || clean_len % 4 != 0 || pad > 2 {
        return None;
    }
    Some((clean_len / 4) * 3 - pad)
}

pub fn sanitize_folder_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let invalid = matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || ch.is_whitespace();
        if invalid {
            if !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        } else {
            out.push(ch);
            prev_dash = false;
        }
    }
    while out.ends_with('.') {
        out.pop();
    }
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    }
}

pub fn compare_bedrock_versions(a: &str, b: &str, unpack_threshold: i32) -> Option<i32> {
    let va = parse_numeric_version(strip_channel_prefix(a), unpack_threshold)?;
    let vb = parse_numeric_version(strip_channel_prefix(b), unpack_threshold)?;
    Some(match va.cmp(&vb) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}

pub fn build_windows_update_soap_request(
    update_id: &str,
    endpoint: &str,
    message_id: &str,
    created: &str,
    expires: &str,
) -> String {
    format!(
        "<s:Envelope xmlns:s=\"http://www.w3.org/2003/05/soap-envelope\" \
xmlns:a=\"http://www.w3.org/2005/08/addressing\" \
xmlns:u=\"http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd\">\
<s:Header>\
<a:Action s:mustUnderstand=\"1\">http://www.microsoft.com/SoftwareDistribution/Server/ClientWebService/GetExtendedUpdateInfo2</a:Action>\
<a:MessageID>urn:uuid:{}</a:MessageID>\
<a:To>{}</a:To>\
<o:Security s:mustUnderstand=\"1\" xmlns:o=\"http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd\">\
<u:Timestamp><u:Created>{}</u:Created><u:Expires>{}</u:Expires></u:Timestamp>\
<t:WindowsUpdateTicketsToken xmlns:t=\"http://schemas.microsoft.com/msus/2014/10/WindowsUpdateAuthorization\" u:id=\"ClientMSA\">\
<t:TicketType Name=\"AAD\" Version=\"1.0\" Policy=\"MBI_SSL\"/>\
</t:WindowsUpdateTicketsToken>\
</o:Security>\
</s:Header>\
<s:Body><GetExtendedUpdateInfo2 xmlns=\"http://www.microsoft.com/SoftwareDistribution/Server/ClientWebService\">\
<protocolVersion>1.81</protocolVersion>\
<updateIDs><UpdateIdentity><UpdateID>{}</UpdateID><RevisionNumber>1</RevisionNumber></UpdateIdentity></updateIDs>\
<infoTypes><XmlUpdateFragmentType>FileUrl</XmlUpdateFragmentType></infoTypes>\
</GetExtendedUpdateInfo2></s:Body>\
</s:Envelope>",
        escape_xml_text(message_id.trim()),
        escape_xml_text(endpoint.trim()),
        escape_xml_text(created.trim()),
        escape_xml_text(expires.trim()),
        escape_xml_text(update_id.trim())
    )
}

fn strip_xml_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut pos = 0;
    while pos < xml.len() {
        if let Some(rel) = xml[pos..].find("<!--") {
            out.push_str(&xml[pos..pos + rel]);
            let c_start = pos + rel + 4;
            let Some(c_end) = xml[c_start..].find("-->") else {
                break;
            };
            pos = c_start + c_end + 3;
        } else {
            out.push_str(&xml[pos..]);
            break;
        }
    }
    out
}

fn extract_xml_element_text<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut pos = 0;
    while let Some(rel) = block[pos..].find(&open) {
        let start = pos + rel + open.len();
        let next = block.as_bytes().get(start).copied()?;
        if next != b'>' && !next.is_ascii_whitespace() {
            pos = start;
            continue;
        }
        let gt_rel = block[start..].find('>')?;
        let text_start = start + gt_rel + 1;
        let close_rel = block[text_start..].find(&close)?;
        return Some(block[text_start..text_start + close_rel].trim());
    }
    None
}

fn is_valid_wu_delivery_url(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }
    authority.eq_ignore_ascii_case("tlu.dl.delivery.mp.microsoft.com")
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct WindowsUpdateLocation {
    pub url: String,
    pub digest_b64: String,
}

pub fn parse_windows_update_location(xml: &str) -> Option<WindowsUpdateLocation> {
    let clean = strip_xml_comments(xml);
    let mut pos = 0;
    while let Some(rel) = clean[pos..].find("<FileLocation") {
        let start = pos + rel + "<FileLocation".len();
        let next = clean.as_bytes().get(start).copied()?;
        if next != b'>' && !next.is_ascii_whitespace() {
            pos = start;
            continue;
        }
        let gt_rel = clean[start..].find('>')?;
        let body_start = start + gt_rel + 1;
        let close_rel = clean[body_start..].find("</FileLocation>")?;
        let body = &clean[body_start..body_start + close_rel];
        pos = body_start + close_rel + "</FileLocation>".len();

        let Some(url_raw) = extract_xml_element_text(body, "Url") else {
            continue;
        };
        let Some(digest_raw) = extract_xml_element_text(body, "FileDigest") else {
            continue;
        };
        let url = unescape_xml_text(url_raw).trim().to_string();
        let digest_b64 = unescape_xml_text(digest_raw).trim().to_string();
        if is_valid_wu_delivery_url(&url) && matches!(base64_decoded_len(&digest_b64), Some(20 | 32)) {
            return Some(WindowsUpdateLocation { url, digest_b64 });
        }
    }
    None
}

pub fn select_bundle_payload_appx(xml: &str) -> Option<String> {
    let clean = strip_xml_comments(xml);
    let mut x64_candidate: Option<String> = None;
    let mut x86_candidate: Option<String> = None;
    let mut fallback: Option<String> = None;

    let mut pos = 0;
    while let Some(rel) = clean[pos..].find("<Package") {
        let tag_start = pos + rel + "<Package".len();
        let next = clean.as_bytes().get(tag_start).copied().unwrap_or(b' ');
        if !next.is_ascii_whitespace() && next != b'>' && next != b'/' {
            pos = tag_start;
            continue;
        }
        let Some(end_rel) = clean[tag_start..].find('>') else {
            break;
        };
        let attrs = &clean[tag_start..tag_start + end_rel];
        pos = tag_start + end_rel + 1;

        let kind = extract_xml_attr(attrs, "Type").unwrap_or("").trim();
        let arch = extract_xml_attr(attrs, "Architecture").unwrap_or("").trim();
        let file_name = extract_xml_attr(attrs, "FileName").unwrap_or("").trim().replace('\\', "/");
        if !kind.eq_ignore_ascii_case("application") || file_name.is_empty() {
            continue;
        }
        if !crate::archive_path::is_safe_relative_archive_path(&file_name) {
            continue;
        }
        if arch.eq_ignore_ascii_case("x64") && x64_candidate.is_none() {
            x64_candidate = Some(file_name);
        } else if arch.eq_ignore_ascii_case("x86") && x86_candidate.is_none() {
            x86_candidate = Some(file_name);
        } else if fallback.is_none() {
            fallback = Some(file_name);
        }
    }

    x64_candidate.or(x86_candidate).or(fallback)
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_query_aumid_by_family(family: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (family.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(family, len) };
        let aumid = query_aumid_by_family(&String::from_utf8_lossy(slice));
        if aumid.is_empty() {
            return false;
        }
        *out = PfByteBuffer::from_vec(aumid.into_bytes());
        true
    })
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
    crate::catch_ffi(|| {
        let v_slice = if version_len == 0 { &[] } else { std::slice::from_raw_parts(version, version_len) };
        let c_slice = if channel_len == 0 { &[] } else { std::slice::from_raw_parts(channel, channel_len) };
        let key = canonical_version_key(&String::from_utf8_lossy(v_slice), &String::from_utf8_lossy(c_slice));
        *out = PfByteBuffer::from_vec(key.into_bytes());
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_strip_channel_prefix(input: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let s = String::from_utf8_lossy(slice);
        let stripped = strip_channel_prefix(&s).to_string();
        *out = PfByteBuffer::from_vec(stripped.into_bytes());
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_compare_versions(
    a: *const u8,
    a_len: usize,
    b: *const u8,
    b_len: usize,
    unpack_threshold: i32,
    out_cmp: *mut i32,
) -> bool {
    if out_cmp.is_null() || (a.is_null() && a_len > 0) || (b.is_null() && b_len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let sa = if a_len == 0 { &[] } else { std::slice::from_raw_parts(a, a_len) };
        let sb = if b_len == 0 { &[] } else { std::slice::from_raw_parts(b, b_len) };
        let Some(cmp) = compare_bedrock_versions(&String::from_utf8_lossy(sa), &String::from_utf8_lossy(sb), unpack_threshold) else {
            return false;
        };
        *out_cmp = cmp;
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_sanitize_folder_segment(input: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let clean = sanitize_folder_segment(&String::from_utf8_lossy(slice));
        *out = PfByteBuffer::from_vec(clean.into_bytes());
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_build_wu_soap_request(
    update_id: *const u8,
    update_id_len: usize,
    endpoint: *const u8,
    endpoint_len: usize,
    message_id: *const u8,
    message_id_len: usize,
    created: *const u8,
    created_len: usize,
    expires: *const u8,
    expires_len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null()
        || (update_id.is_null() && update_id_len > 0)
        || (endpoint.is_null() && endpoint_len > 0)
        || (message_id.is_null() && message_id_len > 0)
        || (created.is_null() && created_len > 0)
        || (expires.is_null() && expires_len > 0)
    {
        return false;
    }
    crate::catch_ffi(|| {
        let s = |ptr: *const u8, len: usize| {
            String::from_utf8_lossy(if len == 0 { &[] } else { std::slice::from_raw_parts(ptr, len) }).into_owned()
        };
        let xml = build_windows_update_soap_request(
            &s(update_id, update_id_len),
            &s(endpoint, endpoint_len),
            &s(message_id, message_id_len),
            &s(created, created_len),
            &s(expires, expires_len),
        );
        *out = PfByteBuffer::from_vec(xml.into_bytes());
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_wu_location(xml: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (xml.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(xml, len) };
        let Some(parsed) = parse_windows_update_location(&String::from_utf8_lossy(slice)) else {
            return false;
        };
        let Ok(bytes) = serde_json::to_vec(&parsed) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_select_bundle_payload_appx(xml: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (xml.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(xml, len) };
        let Some(appx) = select_bundle_payload_appx(&String::from_utf8_lossy(slice)) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(appx.into_bytes());
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_gdk_catalog(json: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (json.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
        let parsed = parse_gdk_catalog_json(slice);
        let Ok(bytes) = serde_json::to_vec(&parsed) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_uwp_catalog(json: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (json.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
        let parsed = parse_uwp_catalog_json(slice);
        let Ok(bytes) = serde_json::to_vec(&parsed) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_scan_winrt_packages(out: *mut PfByteBuffer) -> bool {
    if out.is_null() {
        return false;
    }
    crate::catch_ffi(|| {
        let pkgs = scan_winrt_packages();
        let Ok(bytes) = serde_json::to_vec(&pkgs) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_manifest_app_id(
    xml: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
    err_out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (xml.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(xml, len) };
        let text = String::from_utf8_lossy(slice);
        match parse_manifest_app_id(&text) {
            Ok(id) => {
                *out = PfByteBuffer::from_vec(id.into_bytes());
                true
            }
            Err(err) => {
                if !err_out.is_null() {
                    *err_out = PfByteBuffer::from_vec(err.into_bytes());
                }
                false
            }
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_find_running_pids(install_dir: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (install_dir.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(install_dir, len) };
        let pids = find_running_game_pids(&String::from_utf8_lossy(slice));
        let Ok(bytes) = serde_json::to_vec(&pids) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_activate_application(
    aumid: *const u8,
    aumid_len: usize,
    args: *const u8,
    args_len: usize,
    pid_out: *mut u32,
    err_out: *mut PfByteBuffer,
) -> bool {
    if (aumid.is_null() && aumid_len > 0) || (args.is_null() && args_len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let aumid_s = String::from_utf8_lossy(if aumid_len == 0 { &[] } else { std::slice::from_raw_parts(aumid, aumid_len) });
        let args_s = String::from_utf8_lossy(if args_len == 0 { &[] } else { std::slice::from_raw_parts(args, args_len) });
        match activate_by_aumid(&aumid_s, &args_s) {
            Ok(pid) => {
                if !pid_out.is_null() {
                    *pid_out = pid;
                }
                true
            }
            Err(err) => {
                if !err_out.is_null() {
                    *err_out = PfByteBuffer::from_vec(err.into_bytes());
                }
                false
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_canonical_version_key() {
        assert_eq!(canonical_version_key("Release 1.26.1301.0", "Release"), "release:1.26.13.1");
        assert_eq!(canonical_version_key("1.26.13.01", "Release"), "release:1.26.13.1");
        assert_ne!(
            canonical_version_key("1.21.100.0", "Release"),
            canonical_version_key("1.21.1.0", "Release")
        );
    }

    #[test]
    fn test_parse_gdk_and_uwp_catalog() {
        let gdk = br#"{"releaseVersions":[{"version":"Release 1.26.13.01","urls":["http://a.cn/x.msixvc","https://a.com/x.msixvc"],"md5":"ABCD"}]}"#;
        let parsed_gdk = parse_gdk_catalog_json(gdk);
        assert_eq!(parsed_gdk.len(), 1);
        assert_eq!(parsed_gdk[0].download_urls, vec!["https://a.com/x.msixvc"]);
        assert_eq!(parsed_gdk[0].md5, "abcd");

        let gdk_http_only = br#"{"releaseVersions":[{"version":"Release 1.26.13.02","urls":["http://a.cn/x.msixvc"]}]}"#;
        assert!(parse_gdk_catalog_json(gdk_http_only).is_empty());

        let uwp = br#"[["1.21.50.0","11111111-2222-3333-4444-555555555555",0]]"#;
        let parsed_uwp = parse_uwp_catalog_json(uwp);
        assert_eq!(parsed_uwp.len(), 1);
        assert_eq!(parsed_uwp[0].channel, "Release");
    }

    #[test]
    fn test_parse_manifest_app_id() {
        let xml = r#"<Package><Applications><!-- <Application Id="Commented" Executable="Minecraft.Windows.exe" /> --><Application Id="Helper" Executable="Helper.exe" /><Application Id="App" Executable="Minecraft.Windows.exe" /></Applications></Package>"#;
        assert_eq!(parse_manifest_app_id(xml).unwrap(), "App");
        assert!(parse_manifest_app_id("   ").is_err());
    }

    #[test]
    fn test_sanitize_folder_and_bedrock_compare() {
        assert_eq!(sanitize_folder_segment(" Release 1.26:13*?. "), "Release-1.26-13-");
        assert_eq!(sanitize_folder_segment("..."), "unknown");
        assert_eq!(compare_bedrock_versions("Release 1.21.100.0", "1.21.1.0", 1000), Some(1));
        assert_eq!(compare_bedrock_versions("1.26.1301.0", "1.26.13.1", 1000), Some(0));
        assert_eq!(compare_bedrock_versions("bad", "1.0.0", 1000), None);
    }

    #[test]
    fn test_wu_soap_location_and_bundle_select() {
        let soap = build_windows_update_soap_request("id&<1>", "https://ep.example/?a=1&b=2", "msg-1", "2026-01-01T00:00:00Z", "2026-01-01T00:05:00Z");
        assert!(soap.contains("id&amp;&lt;1&gt;"));
        assert!(soap.contains("https://ep.example/?a=1&amp;b=2"));

        let sha1_b64 = "AAAAAAAAAAAAAAAAAAAAAAAAAAA="; // 20 bytes
        let wu_xml = format!(
            "<r><FileLocation><Url>https://evil.example/a</Url><FileDigest>{sha1_b64}</FileDigest></FileLocation>\
<FileLocation><Url>https://tlu.dl.delivery.mp.microsoft.com/filestreamingservice/a?x=1&amp;y=2</Url><FileDigest>{sha1_b64}</FileDigest></FileLocation></r>"
        );
        let loc = parse_windows_update_location(&wu_xml).unwrap();
        assert_eq!(loc.url, "https://tlu.dl.delivery.mp.microsoft.com/filestreamingservice/a?x=1&y=2");

        let bundle = r#"<Bundle><Packages>
            <!-- <Package Type="application" Architecture="x64" FileName="comment.appx" /> -->
            <Package Type="application" Architecture="x64" FileName="../evil.appx" />
            <Package Type="application" Architecture="x86" FileName="mc_x86.appx" />
            <Package Type="application" Architecture="x64" FileName="mc_x64.appx" />
        </Packages></Bundle>"#;
        assert_eq!(select_bundle_payload_appx(bundle).as_deref(), Some("mc_x64.appx"));
    }

    #[test]
    fn test_parse_pack_manifest_kind() {
        assert_eq!(parse_pack_manifest_kind(br#"{"modules":[{"type":"resources"}]}"#), Some("resource_packs"));
        assert_eq!(parse_pack_manifest_kind(br#"{"modules":[{"type":"data"}]}"#), Some("behavior_packs"));
        assert_eq!(parse_pack_manifest_kind(br#"{"modules":[{"type":"skin_pack"}]}"#), Some("skin_packs"));
        assert_eq!(parse_pack_manifest_kind(br#"{"modules":[{"type":"unknown"}]}"#), None);
    }
}

pub fn parse_pack_manifest_kind(json: &[u8]) -> Option<&'static str> {
    let doc: serde_json::Value = serde_json::from_slice(json).ok()?;
    let modules = doc.get("modules")?.as_array()?;
    for m in modules {
        match m.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "resources" => return Some("resource_packs"),
            "data" => return Some("behavior_packs"),
            "skin_pack" => return Some("skin_packs"),
            _ => {}
        }
    }
    None
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_parse_pack_manifest_kind(
    json: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (json.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
    let res = std::panic::catch_unwind(|| parse_pack_manifest_kind(slice));
    match res {
        Ok(Some(kind)) => {
            *out = PfByteBuffer::from_vec(kind.as_bytes().to_vec());
            true
        }
        _ => false,
    }
}
