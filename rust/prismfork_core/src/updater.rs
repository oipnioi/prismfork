use serde::Serialize;
use serde_json::Value;

use crate::PfByteBuffer;

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ParsedReleaseInfo {
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub is_newer: bool,
}

fn parse_ver_tuple(raw: &str) -> Vec<u32> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let main_part = clean.split(['-', '+']).next().unwrap_or("");
    main_part
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect()
}

pub fn is_version_newer(latest_tag: &str, current_version: &str) -> bool {
    let a = parse_ver_tuple(latest_tag);
    let b = parse_ver_tuple(current_version);
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        if va != vb {
            return va > vb;
        }
    }
    false
}

pub fn parse_github_release(json: &[u8], current_version: &str) -> Option<ParsedReleaseInfo> {
    let doc: Value = serde_json::from_slice(json).ok()?;
    let release_obj = if let Some(obj) = doc.as_object() {
        obj.clone()
    } else if let Some(arr) = doc.as_array() {
        arr.iter()
            .filter_map(|v| v.as_object())
            .find(|obj| !obj.get("draft").and_then(|v| v.as_bool()).unwrap_or(false))?
            .clone()
    } else {
        return None;
    };

    let tag = release_obj.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let raw_name = release_obj.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    let name = if raw_name.is_empty() { tag.clone() } else { raw_name.to_string() };
    let notes = release_obj.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let html_url = release_obj.get("html_url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let is_newer = is_version_newer(&tag, current_version);

    Some(ParsedReleaseInfo {
        tag,
        name,
        notes,
        html_url,
        is_newer,
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_updater_parse_github_release(
    json: *const u8,
    len: usize,
    current_version: *const u8,
    current_len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (json.is_null() && len > 0) || (current_version.is_null() && current_len > 0) {
        return false;
    }
    let json_slice = if len == 0 { &[] } else { std::slice::from_raw_parts(json, len) };
    let ver_slice = if current_len == 0 { &[] } else { std::slice::from_raw_parts(current_version, current_len) };
    let current = String::from_utf8_lossy(ver_slice);
    let Some(parsed) = parse_github_release(json_slice, &current) else {
        return false;
    };
    let Ok(bytes) = serde_json::to_vec(&parsed) else {
        return false;
    };
    *out = PfByteBuffer::from_vec(bytes);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare_and_release_parse() {
        assert!(is_version_newer("v1.0.1", "1.0.0"));
        assert!(!is_version_newer("v1.0.0", "1.0.0"));
        let json = br#"{"tag_name":"v1.2.0","name":"PrismFork 1.2.0","body":"Notes","html_url":"https://github.com/oipnioi/prismfork/releases/tag/v1.2.0"}"#;
        let info = parse_github_release(json, "1.0.0").unwrap();
        assert!(info.is_newer);
        assert_eq!(info.tag, "v1.2.0");
    }
}
