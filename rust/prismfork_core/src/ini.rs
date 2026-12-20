use std::collections::HashMap;

use crate::PfByteBuffer;

// Matches launcher/settings/INIFile.cpp unescape(): \n, \t, \#, and \X -> X (dropping a stray trailing '\').
pub fn unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('#') => out.push('#'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

// Matches launcher/settings/INIFile.cpp unquote(): only strip outer quotes when value contains ';', '=', or ','.
pub fn unquote(input: &str) -> String {
    if (input.contains(';') || input.contains('=') || input.contains(','))
        && input.len() >= 2
        && input.starts_with('"')
        && input.ends_with('"')
    {
        input[1..input.len() - 1].to_string()
    } else {
        input.to_string()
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
                // Match INIFile.cpp: unescape first, then unquote.
                map.insert(key.to_string(), unquote(&unescape(v.trim())));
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
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else {
            return false;
        };
        let map = parse_old_file_format(s);
        let Ok(bytes) = serde_json::to_vec(&map) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ini_escaped_hash_and_unquote_order() {
        let src = concat!(
            "color=\\#10B981 # emerald\n",
            "literal=\\\\# trailing comment\n",
            "plainQuoted=\"plain\"\n",
            "Wrapperommand=\"\\\"$INST_JAVA\\\" -jar packwiz.jar =\"\n",
            "# full comment\n",
        );
        let map = parse_old_file_format(src);
        assert_eq!(map.get("color").map(|s| s.as_str()), Some("#10B981"));
        assert_eq!(map.get("literal").map(|s| s.as_str()), Some("\\"));
        assert_eq!(map.get("plainQuoted").map(|s| s.as_str()), Some("\"plain\""));
        assert_eq!(
            map.get("Wrapperommand").map(|s| s.as_str()),
            Some("\"$INST_JAVA\" -jar packwiz.jar =")
        );
        assert_eq!(map.len(), 4);
    }

    #[test]
    fn test_ini_empty_and_malformed() {
        assert!(parse_old_file_format("").is_empty());
        assert!(parse_old_file_format("no_equals_here\n=empty_key\n").is_empty());
    }
}
