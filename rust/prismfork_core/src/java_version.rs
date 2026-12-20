use serde::Serialize;

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParsedJavaVersion {
    pub parseable: bool,
    pub major: u32,
    pub minor: u32,
    pub security: u32,
    pub prerelease: String,
}

impl ParsedJavaVersion {
    pub fn unparseable() -> Self {
        Self {
            parseable: false,
            major: 0,
            minor: 0,
            security: 0,
            prerelease: String::new(),
        }
    }

    pub fn requires_perm_gen(&self) -> bool {
        !self.parseable || self.major < 8
    }

    pub fn defaults_to_utf8(&self) -> bool {
        self.parseable && self.major >= 18
    }

    pub fn is_modular(&self) -> bool {
        self.parseable && self.major >= 9
    }
}

pub fn parse_java_version(raw: &str) -> ParsedJavaVersion {
    let s = raw.trim();
    if s.is_empty() {
        return ParsedJavaVersion::unparseable();
    }
    let (ver_part, pre) = match s.split_once('-') {
        Some((v, p)) => (v, p.to_string()),
        None => (s, String::new()),
    };
    let (dot_part, underscore_sec) = match ver_part.split_once('_') {
        Some((d, u)) => (d, u.parse::<u32>().ok()),
        None => (ver_part, None),
    };
    let nums: Vec<u32> = dot_part
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    if nums.is_empty() {
        return ParsedJavaVersion::unparseable();
    }
    let (major, minor, security) = if nums[0] == 1 && nums.len() >= 2 {
        (
            nums[1],
            nums.get(2).copied().unwrap_or(0),
            underscore_sec.or_else(|| nums.get(3).copied()).unwrap_or(0),
        )
    } else {
        (
            nums[0],
            nums.get(1).copied().unwrap_or(0),
            underscore_sec.or_else(|| nums.get(2).copied()).unwrap_or(0),
        )
    };
    ParsedJavaVersion {
        parseable: true,
        major,
        minor,
        security,
        prerelease: pre,
    }
}

pub fn compare_java_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let pa = parse_java_version(a);
    let pb = parse_java_version(b);
    (pa.major, pa.minor, pa.security)
        .cmp(&(pb.major, pb.minor, pb.security))
        .then_with(|| match (pa.prerelease.is_empty(), pb.prerelease.is_empty()) {
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => pa.prerelease.cmp(&pb.prerelease),
        })
}

#[no_mangle]
pub unsafe extern "C" fn pf_java_version_parse(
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
        let parsed = parse_java_version(s);
        let Ok(bytes) = serde_json::to_vec(&parsed) else { return false };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_java_version_compare(
    a: *const u8,
    a_len: usize,
    b: *const u8,
    b_len: usize,
    out_cmp: *mut i32,
) -> bool {
    catch_ffi(|| {
        if out_cmp.is_null() || (a.is_null() && a_len > 0) || (b.is_null() && b_len > 0) {
            return false;
        }
        let sa = if a_len == 0 { &[] } else { std::slice::from_raw_parts(a, a_len) };
        let sb = if b_len == 0 { &[] } else { std::slice::from_raw_parts(b, b_len) };
        let (Ok(va), Ok(vb)) = (std::str::from_utf8(sa), std::str::from_utf8(sb)) else {
            return false;
        };
        *out_cmp = match compare_java_versions(va, vb) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        };
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_legacy_and_modern() {
        let j8 = parse_java_version("1.8.0_312");
        assert_eq!((j8.major, j8.minor, j8.security), (8, 0, 312));
        assert!(!j8.requires_perm_gen());
        assert!(!j8.is_modular());

        let j21 = parse_java_version("21.0.2-ea");
        assert_eq!((j21.major, j21.minor, j21.security), (21, 0, 2));
        assert_eq!(j21.prerelease, "ea");
        assert!(j21.defaults_to_utf8());
        assert!(j21.is_modular());

        assert_eq!(compare_java_versions("21.0.2", "21.0.2-ea"), std::cmp::Ordering::Greater);
        assert!(!parse_java_version("").parseable);
    }
}
