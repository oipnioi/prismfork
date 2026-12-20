use crate::PfByteBuffer;

fn is_word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn find_closing_quote(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == quote {
            let mut backslashes = 0;
            let mut j = i;
            while j > start && bytes[j - 1] == b'\\' {
                backslashes += 1;
                j -= 1;
            }
            if backslashes % 2 == 0 {
                return i;
            }
        }
        i += 1;
    }
    bytes.len()
}

fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    let n = bytes.len();
    while i < n {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
        } else if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
        } else {
            break;
        }
    }
    i
}

fn parse_rules_block(selector: &str, block: &str, out: &mut Vec<u8>) {
    let bytes = block.as_bytes();
    let mut i = 0;
    let n = bytes.len();

    while i < n {
        i = skip_ws_and_comments(bytes, i);
        if i >= n {
            break;
        }

        let prop_start = i;
        while i < n && !bytes[i].is_ascii_whitespace() && bytes[i] != b':' {
            i += 1;
        }
        let prop = &block[prop_start..i];
        while i < n && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n || bytes[i] != b':' {
            while i < n && bytes[i] != b';' {
                i += 1;
            }
            if i < n {
                i += 1;
            }
            continue;
        }
        i += 1; // skip ':'
        while i < n && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }

        let value: &str;
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let val_start = i;
            i = find_closing_quote(bytes, val_start, quote);
            value = &block[val_start..i];
            if i < n && bytes[i] == quote {
                i += 1;
            }
        } else {
            let val_start = i;
            while i < n && !bytes[i].is_ascii_whitespace() && bytes[i] != b';' {
                i += 1;
            }
            value = &block[val_start..i];
        }

        if !prop.is_empty() {
            out.extend_from_slice(selector.as_bytes());
            out.push(b'.');
            out.extend_from_slice(prop.as_bytes());
            out.push(0);
            out.extend_from_slice(value.as_bytes());
            out.push(0);
        }

        while i < n && bytes[i] != b';' {
            i += 1;
        }
        if i < n {
            i += 1;
        }
    }
}

pub fn parse_qdcss(input: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    let n = bytes.len();

    while i < n {
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }
        if bytes[i] == b'#' || bytes[i] == b'.' {
            i += 1;
        }
        let sel_start = i;
        if i < n && bytes[i] == b'@' {
            i += 1;
        }
        let word_start = i;
        while i < n && is_word_char(bytes[i]) {
            i += 1;
        }
        if i == word_start {
            i = sel_start + 1;
            continue;
        }
        let selector = &input[sel_start..i];
        while i < n && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n || bytes[i] != b'{' {
            continue;
        }
        i += 1; // skip '{'
        let block_start = i;
        while i < n && bytes[i] != b'}' {
            if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(n);
                continue;
            }
            if bytes[i] == b'"' || bytes[i] == b'\'' {
                let q = bytes[i];
                let end = find_closing_quote(bytes, i + 1, q);
                i = if end < n { end + 1 } else { n };
                continue;
            }
            i += 1;
        }
        if i >= n {
            break;
        }
        let block = &input[block_start..i];
        i += 1; // skip '}'
        parse_rules_block(selector, block, &mut out);
    }

    out
}

#[no_mangle]
pub unsafe extern "C" fn pf_qdcss_parse(css: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (css.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(css, len) };
        let text = String::from_utf8_lossy(slice);
        *out = PfByteBuffer::from_vec(parse_qdcss(&text));
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_qdcss_basic() {
        let css = r#"
            /* comment with { braces } */
            @theme {
                /* note: inside block */ name: "PrismFork Dark";
                accent: '#10B981';
            }
            .button { color: #fff; }
        "#;
        let raw = parse_qdcss(css);
        let parts: Vec<&str> = raw.split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| std::str::from_utf8(s).unwrap()).collect();
        assert_eq!(parts, vec!["@theme.name", "PrismFork Dark", "@theme.accent", "#10B981", "button.color", "#fff"]);
    }

    #[test]
    fn test_parse_qdcss_escaped_backslash_and_hyphen_selector() {
        let css = r#".dark-emerald { path: "C:\\"; trailing: "}"; }"#;
        let raw = parse_qdcss(css);
        let parts: Vec<&str> = raw.split(|&b| b == 0).filter(|s| !s.is_empty()).map(|s| std::str::from_utf8(s).unwrap()).collect();
        assert_eq!(parts, vec!["dark-emerald.path", r"C:\\", "dark-emerald.trailing", "}"]);
    }
}
