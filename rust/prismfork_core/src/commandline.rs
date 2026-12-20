use std::collections::HashMap;
use std::panic::catch_unwind;

use crate::PfByteBuffer;

pub fn split_args(args: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;

    for ch in args.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            has_token = true;
            continue;
        }
        match ch {
            '\\' if !in_single => {
                escaped = true;
                has_token = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                has_token = true;
            }
            '"' if !in_single => {
                in_double = !in_double;
                has_token = true;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if has_token {
                    result.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            _ => {
                current.push(ch);
                has_token = true;
            }
        }
    }
    if has_token {
        result.push(current);
    }
    result
}

pub fn expand_variables(input: &str, vars: &HashMap<String, String>) -> String {
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < n {
        if chars[i] == '$' && i + 1 < n {
            if chars[i + 1] == '{' {
                if let Some(close_rel) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let key: String = chars[i + 2..i + 2 + close_rel].iter().collect();
                    if let Some(val) = vars.get(&key) {
                        out.push_str(val);
                    } else {
                        out.push_str("${");
                        out.push_str(&key);
                        out.push('}');
                    }
                    i = i + 2 + close_rel + 1;
                    continue;
                }
            } else if chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_' {
                let mut end = i + 2;
                while end < n && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                    end += 1;
                }
                let key: String = chars[i + 1..end].iter().collect();
                if let Some(val) = vars.get(&key) {
                    out.push_str(val);
                } else {
                    out.push('$');
                    out.push_str(&key);
                }
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn quote_for_split_command(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for ch in arg.chars() {
        if ch == '"' || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

#[no_mangle]
pub unsafe extern "C" fn pf_cmdline_split_args(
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
        let args = split_args(s);
        serde_json::to_vec(&args).ok()
    });
    match res {
        Ok(Some(bytes)) => {
            *out = PfByteBuffer::from_vec(bytes);
            true
        }
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_cmdline_expand_variables(
    input: *const u8,
    input_len: usize,
    vars_json: *const u8,
    vars_len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (input.is_null() && input_len > 0) || (vars_json.is_null() && vars_len > 0) {
        return false;
    }
    let in_slice = if input_len == 0 { &[] } else { std::slice::from_raw_parts(input, input_len) };
    let v_slice = if vars_len == 0 { &[] } else { std::slice::from_raw_parts(vars_json, vars_len) };
    let res = catch_unwind(|| {
        let s = std::str::from_utf8(in_slice).ok()?;
        let vars: HashMap<String, String> = if v_slice.is_empty() {
            HashMap::new()
        } else {
            serde_json::from_slice(v_slice).ok()?
        };
        Some(expand_variables(s, &vars).into_bytes())
    });
    match res {
        Ok(Some(bytes)) => {
            *out = PfByteBuffer::from_vec(bytes);
            true
        }
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_cmdline_quote(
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
        Some(quote_for_split_command(s).into_bytes())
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
    fn test_split_args() {
        assert_eq!(split_args(r#"-a "hello world" 'c d' e\ f"#), vec!["-a", "hello world", "c d", "e f"]);
    }

    #[test]
    fn test_expand_variables() {
        let mut vars = HashMap::new();
        vars.insert("FOO".to_string(), "bar".to_string());
        assert_eq!(expand_variables("$FOO ${FOO} $BAZ", &vars), "bar bar $BAZ");
    }

    #[test]
    fn test_quote_for_split_command() {
        assert_eq!(quote_for_split_command("plain"), "plain");
        assert_eq!(quote_for_split_command("two words"), "\"two words\"");
        assert_eq!(quote_for_split_command(r#"a"b\c"#), r#""a\"b\\c""#);
    }
}
