use std::panic::catch_unwind;

fn is_windows_reserved_device_name(component: &str) -> bool {
    // Strip alternate data stream (:ADS) and extension (.txt, etc.)
    let before_ads = component.split(':').next().unwrap_or(component);
    let stem = before_ads.split('.').next().unwrap_or(before_ads).trim_end();
    if stem.is_empty() {
        return false;
    }
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    for prefix in ["COM", "LPT"] {
        if let Some(rest) = upper.strip_prefix(prefix) {
            if matches!(
                rest,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            ) {
                return true;
            }
        }
    }
    false
}

/// Clean-room validator for relative archive entry paths.
/// Rejects empty paths, absolute paths, drive prefixes, UNC paths, `..`,
/// backslashes, NUL bytes, and Windows reserved DOS device names.
pub fn is_safe_relative_archive_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return false;
    }
    if path.starts_with('/') {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    if path.starts_with("//") {
        return false;
    }
    for comp in path.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." {
            return false;
        }
        if is_windows_reserved_device_name(comp) {
            return false;
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn pf_is_safe_relative_archive_path(
    input: *const u8,
    len: usize,
) -> bool {
    if input.is_null() && len > 0 {
        return false;
    }
    let slice = if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(input, len)
    };
    matches!(
        catch_unwind(|| {
            let s = std::str::from_utf8(slice).ok()?;
            Some(is_safe_relative_archive_path(s))
        }),
        Ok(Some(true))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_paths() {
        assert!(is_safe_relative_archive_path("mods/sodium.jar"));
        assert!(is_safe_relative_archive_path("config/app.toml"));
        assert!(is_safe_relative_archive_path("a/b/c.txt"));
        assert!(is_safe_relative_archive_path("console.log"));
    }

    #[test]
    fn test_rejects_unsafe_paths() {
        assert!(!is_safe_relative_archive_path(""));
        assert!(!is_safe_relative_archive_path("/etc/passwd"));
        assert!(!is_safe_relative_archive_path("C:/Windows/System32/cmd.exe"));
        assert!(!is_safe_relative_archive_path("//server/share/file"));
        assert!(!is_safe_relative_archive_path("mods/../secret.txt"));
        assert!(!is_safe_relative_archive_path("mods\\sodium.jar"));
        assert!(!is_safe_relative_archive_path("mods/a\0b.jar"));
        assert!(!is_safe_relative_archive_path("mods//a.jar"));
        assert!(!is_safe_relative_archive_path("mods/./a.jar"));
    }

    #[test]
    fn test_rejects_windows_reserved_names() {
        assert!(!is_safe_relative_archive_path("CON"));
        assert!(!is_safe_relative_archive_path("dir/nul.txt"));
        assert!(!is_safe_relative_archive_path("dir/com1:stream"));
        assert!(!is_safe_relative_archive_path("dir/LPT9.log"));
        assert!(!is_safe_relative_archive_path("dir/COM¹"));
        assert!(!is_safe_relative_archive_path("CONIN$"));
        assert!(!is_safe_relative_archive_path("CONOUT$.txt"));
    }
}
