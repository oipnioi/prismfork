use std::collections::HashMap;

use crate::PfByteBuffer;

// Matches launcher/Commandline.cpp splitArgs behavior:
// backslashes are literal outside quotes, and inside quotes only escape the matching quote or '\'.
pub fn split_args(args: &str) -> Vec<String> {
    let chars: Vec<char> = args.chars().collect();
    let n = chars.len();
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;
    let mut escaped = false;

    for (i, &ch) in chars.iter().enumerate() {
        if escaped {
            current.push(ch);
            escaped = false;
        } else if let Some(q) = in_quote {
            if ch == '\\' && i + 1 < n && (chars[i + 1] == q || chars[i + 1] == '\\') {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            } else {
                current.push(ch);
            }
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                result.push(std::mem::take(&mut current));
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

pub fn expand_variables(input: &str, vars: &HashMap<String, String>) -> String {
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(input.len());

    #[derive(Clone, Copy)]
    enum State {
        Base,
        MaybeBrace,
        Variable(usize),
        Brace(usize),
    }

    let mut state = State::Base;
    let mut i = 0;
    while i < n {
        let c = chars[i];
        match state {
            State::Base => {
                if c == '$' {
                    state = State::MaybeBrace;
                } else {
                    out.push(c);
                }
                i += 1;
            }
            State::MaybeBrace => {
                if c == '{' {
                    state = State::Brace(i + 1);
                } else if c.is_alphanumeric() || c == '_' {
                    state = State::Variable(i);
                } else {
                    out.push('$');
                    out.push(c);
                    state = State::Base;
                }
                i += 1;
            }
            State::Brace(start) => {
                if c == '}' {
                    let key: String = chars[start..i].iter().collect();
                    match vars.get(&key) {
                        Some(val) if !val.is_empty() => out.push_str(val),
                        _ => {
                            out.push_str("${");
                            out.push_str(&key);
                            out.push('}');
                        }
                    }
                    state = State::Base;
                }
                i += 1;
            }
            State::Variable(start) => {
                if !(c.is_alphanumeric() || c == '_') {
                    let key: String = chars[start..i].iter().collect();
                    match vars.get(&key) {
                        Some(val) if !val.is_empty() => out.push_str(val),
                        _ => {
                            out.push('$');
                            out.push_str(&key);
                        }
                    }
                    state = State::Base;
                    continue;
                }
                i += 1;
            }
        }
    }

    match state {
        State::Base => {}
        State::MaybeBrace => out.push('$'),
        State::Variable(start) => {
            let key: String = chars[start..].iter().collect();
            match vars.get(&key) {
                Some(val) if !val.is_empty() => out.push_str(val),
                _ => {
                    out.push('$');
                    out.push_str(&key);
                }
            }
        }
        State::Brace(start) => {
            out.push_str("${");
            for &ch in &chars[start..] {
                out.push(ch);
            }
        }
    }
    out
}

pub fn quote_for_split_command(arg: &str) -> String {
    if !arg.contains(' ') {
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
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Some(s) = std::str::from_utf8(slice).ok() else {
            return false;
        };
        let args = split_args(s);
        let Ok(bytes) = serde_json::to_vec(&args) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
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
    crate::catch_ffi(|| {
        let in_slice = if input_len == 0 { &[] } else { std::slice::from_raw_parts(input, input_len) };
        let v_slice = if vars_len == 0 { &[] } else { std::slice::from_raw_parts(vars_json, vars_len) };
        let Ok(s) = std::str::from_utf8(in_slice) else {
            return false;
        };
        let vars: HashMap<String, String> = if v_slice.is_empty() {
            HashMap::new()
        } else {
            let Ok(parsed) = serde_json::from_slice(v_slice) else {
                return false;
            };
            parsed
        };
        *out = PfByteBuffer::from_vec(expand_variables(s, &vars).into_bytes());
        true
    })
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
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(quote_for_split_command(s).into_bytes());
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_args() {
        assert_eq!(split_args(r#"-a "hello world" 'c d' C:\Users\Bob"#), vec!["-a", "hello world", "c d", r"C:\Users\Bob"]);
        assert_eq!(split_args(r#""C:\Users\Bob" "a\"b\\c" "" ''"#), vec![r"C:\Users\Bob", r#"a"b\c"#]);
        assert_eq!(split_args(""), Vec::<String>::new());
    }

    #[test]
    fn test_expand_variables() {
        let mut vars = HashMap::new();
        vars.insert("FOO".to_string(), "bar".to_string());
        vars.insert("EMPTY".to_string(), String::new());
        vars.insert("1VAR".to_string(), "num".to_string());
        assert_eq!(expand_variables("$FOO ${FOO} $BAZ $EMPTY ${EMPTY} $1VAR $FOO$FOO", &vars), "bar bar $BAZ $EMPTY ${EMPTY} num barbar");
        assert_eq!(expand_variables("${UNCLOSED", &vars), "${UNCLOSED");
    }

    #[test]
    fn test_quote_for_split_command() {
        assert_eq!(quote_for_split_command("plain"), "plain");
        assert_eq!(quote_for_split_command(r"C:\NoSpace\file.exe"), r"C:\NoSpace\file.exe");
        assert_eq!(quote_for_split_command(r#"two "words" \here"#), r#""two \"words\" \\here""#);
    }
}
