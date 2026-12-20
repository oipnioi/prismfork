use std::cmp::Ordering;

use serde::Serialize;

use crate::PfByteBuffer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SectionKind {
    Null,
    Numeric,
    PreRelease,
    Textual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionSection {
    pub kind: SectionKind,
    pub value: String,
}

/// Faithful port of launcher/Version.cpp (FlexVer + Modrinth space Pre-Release rule).
pub fn parse_sections(raw: &str) -> Vec<VersionSection> {
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let mut sections = Vec::new();
    let mut i = 0;

    while i < len {
        let mut kind = SectionKind::Textual;
        let mut value = String::new();
        let c = chars[i];
        if c == '+' {
            break;
        }
        if c == '-' || c == ' ' {
            value.push(c);
            i += 1;
            if i < len && !chars[i].is_ascii_digit() {
                kind = SectionKind::PreRelease;
            }
        } else if c.is_ascii_digit() {
            kind = SectionKind::Numeric;
        }
        while i < len {
            let r = chars[i];
            if (r.is_ascii_digit() != (kind == SectionKind::Numeric))
                || (r == ' ' && kind == SectionKind::Numeric)
                || (r == '-' && kind != SectionKind::PreRelease)
                || r == '+'
            {
                break;
            }
            value.push(r);
            i += 1;
        }
        if !value.is_empty() {
            if kind == SectionKind::Numeric {
                let stripped = value.trim_start_matches('0');
                value = stripped.to_string();
            }
            sections.push(VersionSection { kind, value });
        }
    }
    sections
}

fn cmp_utf16(a: &str, b: &str) -> Ordering {
    let mut ia = a.encode_utf16();
    let mut ib = b.encode_utf16();
    loop {
        match (ia.next(), ib.next()) {
            (Some(ua), Some(ub)) if ua != ub => return ua.cmp(&ub),
            (Some(_), Some(_)) => continue,
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn cmp_section(a: Option<&VersionSection>, b: Option<&VersionSection>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(sb)) => {
            if sb.kind == SectionKind::PreRelease {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        }
        (Some(sa), None) => {
            if sa.kind == SectionKind::PreRelease {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
        (Some(sa), Some(sb)) => {
            if sa.kind == SectionKind::Numeric && sb.kind == SectionKind::Numeric {
                sa.value
                    .len()
                    .cmp(&sb.value.len())
                    .then_with(|| sa.value.cmp(&sb.value))
            } else {
                cmp_utf16(&sa.value, &sb.value)
            }
        }
    }
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let ta = parse_sections(a);
    let tb = parse_sections(b);
    let max_len = ta.len().max(tb.len());
    for i in 0..max_len {
        let ord = cmp_section(ta.get(i), tb.get(i));
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

#[no_mangle]
pub unsafe extern "C" fn pf_version_parse_sections(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else {
            return false;
        };
        let sections = parse_sections(s);
        let Ok(bytes) = serde_json::to_vec(&sections) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_version_compare(
    a: *const u8,
    a_len: usize,
    b: *const u8,
    b_len: usize,
    out_cmp: *mut i32,
) -> bool {
    if out_cmp.is_null() || (a.is_null() && a_len > 0) || (b.is_null() && b_len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let sa = if a_len == 0 { &[] } else { std::slice::from_raw_parts(a, a_len) };
        let sb = if b_len == 0 { &[] } else { std::slice::from_raw_parts(b, b_len) };
        let (Ok(va), Ok(vb)) = (std::str::from_utf8(sa), std::str::from_utf8(sb)) else {
            return false;
        };
        *out_cmp = match compare_versions(va, vb) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        };
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare_rules() {
        // Matches tests/Version_test.cpp & tests/testdata/Version/test_vectors.txt
        assert_eq!(compare_versions("1.2", "1.2.0"), Ordering::Less);
        assert_eq!(compare_versions("1.10 Pre-Release 1", "1.10-pre1"), Ordering::Less);
        assert_eq!(compare_versions("1.10-pre1", "1.10"), Ordering::Less);
        assert_eq!(compare_versions("1.10 Pre-Release 1", "1.10"), Ordering::Less);
        assert_eq!(compare_versions("1.5", "1.5-2"), Ordering::Less);
        assert_eq!(compare_versions("1.16.5-10", "1.16.5"), Ordering::Greater);
        assert_eq!(compare_versions("a-a", "a"), Ordering::Less);
        assert_eq!(compare_versions("a+a", "a"), Ordering::Equal);
        assert_eq!(compare_versions("a0-a", "a0=a"), Ordering::Less);
        assert_eq!(compare_versions("-a-", "-a!"), Ordering::Greater);
        assert_eq!(compare_versions("0000.0.0", "0.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.0.01", "1.0.1"), Ordering::Equal);
        assert_eq!(compare_versions("b1.7.3", "a1.2.6"), Ordering::Greater);
        assert_eq!(compare_versions("0.6.0-1.18.x", "0.9.beta-1.18.x"), Ordering::Less);
        assert_eq!(compare_versions("1.21.10", "1.21.2"), Ordering::Greater);
        assert_eq!(compare_versions("", ""), Ordering::Equal);
    }
}
