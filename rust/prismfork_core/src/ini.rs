use std::collections::HashMap;
use std::panic::catch_unwind;

use crate::PfByteBuffer;

pub fn unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('#') => out.push('#'),
                Some('=') => out.push('='),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn unquote(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_quotes = false;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            in_quotes = !in_quotes;
        } else if bytes[i] == b'#' && !in_quotes {
            return &line[..i];
        }
        i += 1;
    }
    line
}

pub fn parse_old_file_format(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw_line in content.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), unescape(&unquote(v)));
            }
        }
    }
    map
}

#[no_mangle]
pub unsafe extern "C" fn pf_ini_parse(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
    let res = catch_unwind(|| {
        let s = std::str::from_utf8(slice).ok()?;
        let map = parse_old_file_format(s);
        serde_json::to_vec(&map).ok()
    });
    match res {
        Ok(Some(bytes)) => {
            *out = PfByteBuffer::from_vec(bytes);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ini_escaped_hash_before_comment() {
        let src = "color=\\#10B981 # emerald\nname=\"hello \\\"world\\\"\"\n# full comment\n";
        let map = parse_old_file_format(src);
        assert_eq!(map.get("color").map(|s| s.as_str()), Some("#10B981"));
        assert_eq!(map.get("name").map(|s| s.as_str()), Some("hello \"world\""));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn test_ini_empty_and_malformed() {
        assert!(parse_old_file_format("").is_empty());
        assert!(parse_old_file_format("no_equals_here\n=empty_key\n").is_empty());
    }
}
