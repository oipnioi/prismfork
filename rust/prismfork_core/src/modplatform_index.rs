use serde::{Deserialize, Serialize};

use crate::archive_path::is_safe_relative_archive_path;
use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModpackAuthor {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedPackSummary {
    #[serde(default)]
    pub addon_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub website_url: String,
    #[serde(default)]
    pub logo_name: String,
    #[serde(default)]
    pub authors: Vec<ModpackAuthor>,
}

pub fn strip_trailing_slashes(url: &str) -> &str {
    url.trim().trim_end_matches('/')
}

pub fn sanitize_logo_filename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if is_safe_relative_archive_path(trimmed) && !trimmed.contains('/') {
        Some(trimmed.to_string())
    } else {
        None
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_modplatform_normalize_url(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else { return false };
        let norm = strip_trailing_slashes(s);
        *out = PfByteBuffer::from_vec(norm.as_bytes().to_vec());
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_modplatform_helpers() {
        assert_eq!(strip_trailing_slashes("https://modrinth.com/mod/sodium///"), "https://modrinth.com/mod/sodium");
        assert_eq!(sanitize_logo_filename("logo.png"), Some("logo.png".to_string()));
        assert_eq!(sanitize_logo_filename("../evil.png"), None);
        assert_eq!(sanitize_logo_filename("CON.png"), None);
    }
}
