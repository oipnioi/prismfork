use std::cmp::Ordering;
use std::panic::catch_unwind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionPart {
    Number(String),
    Text(String),
}

fn normalize_number(s: &str) -> String {
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn tokenize_version(raw: &str) -> Vec<VersionPart> {
    let without_build = raw.trim().split('+').next().unwrap_or("");
    let normalized = without_build.replace(" Pre-Release ", "-pre.");
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut in_digit: Option<bool> = None;

    for ch in normalized.chars() {
        if matches!(ch, '.' | '-' | '_' | ' ') {
            if !buf.is_empty() {
                let is_num = in_digit.unwrap_or(false);
                parts.push(if is_num {
                    VersionPart::Number(normalize_number(&buf))
                } else {
                    VersionPart::Text(buf.to_ascii_lowercase())
                });
                buf.clear();
                in_digit = None;
            }
            continue;
        }
        let d = ch.is_ascii_digit();
        if let Some(prev) = in_digit {
            if prev != d && !buf.is_empty() {
                parts.push(if prev {
                    VersionPart::Number(normalize_number(&buf))
                } else {
                    VersionPart::Text(buf.to_ascii_lowercase())
                });
                buf.clear();
            }
        }
        in_digit = Some(d);
        buf.push(ch);
    }
    if !buf.is_empty() {
        let is_num = in_digit.unwrap_or(false);
        parts.push(if is_num {
            VersionPart::Number(normalize_number(&buf))
        } else {
            VersionPart::Text(buf.to_ascii_lowercase())
        });
    }
    parts
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let ta = tokenize_version(a);
    let tb = tokenize_version(b);
    let max_len = ta.len().max(tb.len());
    for i in 0..max_len {
        let ord = match (ta.get(i), tb.get(i)) {
            (Some(VersionPart::Number(na)), Some(VersionPart::Number(nb))) => {
                na.len().cmp(&nb.len()).then_with(|| na.cmp(nb))
            }
            (Some(VersionPart::Text(sa)), Some(VersionPart::Text(sb))) => sa.cmp(sb),
            (Some(VersionPart::Number(_)), Some(VersionPart::Text(_))) => Ordering::Greater,
            (Some(VersionPart::Text(_)), Some(VersionPart::Number(_))) => Ordering::Less,
            (Some(VersionPart::Number(na)), None) => {
                if na == "0" { Ordering::Equal } else { Ordering::Greater }
            }
            (None, Some(VersionPart::Number(nb))) => {
                if nb == "0" { Ordering::Equal } else { Ordering::Less }
            }
            (Some(VersionPart::Text(_)), None) => Ordering::Less,
            (None, Some(VersionPart::Text(_))) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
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
    let sa = if a_len == 0 { &[] } else { std::slice::from_raw_parts(a, a_len) };
    let sb = if b_len == 0 { &[] } else { std::slice::from_raw_parts(b, b_len) };
    let res = catch_unwind(|| {
        let va = std::str::from_utf8(sa).ok()?;
        let vb = std::str::from_utf8(sb).ok()?;
        Some(match compare_versions(va, vb) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        })
    });
    match res {
        Ok(Some(v)) => {
            *out_cmp = v;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare_rules() {
        assert_eq!(compare_versions("1.20", "1.20 Pre-Release 1"), Ordering::Greater);
        assert_eq!(compare_versions("1.02.003", "1.2.3+build.45"), Ordering::Equal);
        assert_eq!(compare_versions("1.21.10", "1.21.2"), Ordering::Greater);
        assert_eq!(compare_versions("", ""), Ordering::Equal);
    }
}
