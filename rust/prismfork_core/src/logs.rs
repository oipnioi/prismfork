use crate::PfByteBuffer;

fn starts_with_ci(haystack: &[u8], pos: usize, needle: &[u8]) -> bool {
    pos + needle.len() <= haystack.len() && haystack[pos..pos + needle.len()].eq_ignore_ascii_case(needle)
}

pub fn anonymize_log(input: &str) -> String {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;

    while i < n {
        if starts_with_ci(b, i, b"C:\\Users\\") {
            let mut end = i + 9;
            while end < n && !matches!(b[end], b'\\' | b'/' | b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            if end > i + 9 {
                out.push_str("C:\\Users\\********");
                if end < n && b[end] == b'\\' {
                    out.push('\\');
                    i = end + 1;
                } else {
                    i = end;
                }
                continue;
            }
        } else if starts_with_ci(b, i, b"C:/Users/") {
            let mut end = i + 9;
            while end < n && !matches!(b[end], b'\\' | b'/' | b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            if end > i + 9 {
                out.push_str("C:/Users/********");
                if end < n && b[end] == b'/' {
                    out.push('/');
                    i = end + 1;
                } else {
                    i = end;
                }
                continue;
            }
        } else if (starts_with_ci(b, i, b"/home/") || starts_with_ci(b, i, b"/Users/"))
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'))
        {
            let is_home = starts_with_ci(b, i, b"/home/");
            let prefix_len = if is_home { 6 } else { 7 };
            let mut end = i + prefix_len;
            while end < n && !matches!(b[end], b'/' | b'\\' | b' ' | b'\t' | b'"' | b'\'' | b':' | b'\r' | b'\n') {
                end += 1;
            }
            if end > i + prefix_len {
                out.push_str(if is_home { "/home/********" } else { "/Users/********" });
                i = end;
                continue;
            }
        } else if starts_with_ci(b, i, b"Authorization: Bearer ") {
            let mut end = i + 22;
            while end < n && !matches!(b[end], b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            out.push_str("Authorization: Bearer <TOKEN>");
            i = end;
            continue;
        } else if starts_with_ci(b, i, b"XBL3.0 x=") {
            let mut end = i + 9;
            while end < n && !matches!(b[end], b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            out.push_str("XBL3.0 x=<TOKEN>");
            i = end;
            continue;
        } else if starts_with_ci(b, i, b"--accessToken ") {
            let mut end = i + 14;
            while end < n && !matches!(b[end], b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            out.push_str("--accessToken <TOKEN>");
            i = end;
            continue;
        } else if starts_with_ci(b, i, b"USERNAME=") {
            let mut end = i + 9;
            while end < n && !matches!(b[end], b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
                end += 1;
            }
            if end > i + 9 {
                out.push_str("USERNAME=********");
                i = end;
                continue;
            }
        } else if starts_with_ci(b, i, b"\"authToken\":\"") {
            let line_end = input[i + 13..].find(['\r', '\n']).map(|p| i + 13 + p).unwrap_or(n);
            if let Some(end_rel) = input[i + 13..line_end].find('"') {
                out.push_str("\"authToken\":\"<TOKEN>\"");
                i = i + 13 + end_rel + 1;
                continue;
            }
        } else if starts_with_ci(b, i, b"\"refreshToken\":\"") {
            let line_end = input[i + 16..].find(['\r', '\n']).map(|p| i + 16 + p).unwrap_or(n);
            if let Some(end_rel) = input[i + 16..line_end].find('"') {
                out.push_str("\"refreshToken\":\"<TOKEN>\"");
                i = i + 16 + end_rel + 1;
                continue;
            }
        } else if starts_with_ci(b, i, b"(Session ID is ") {
            let line_end = input[i + 15..].find(['\r', '\n']).map(|p| i + 15 + p).unwrap_or(n);
            if let Some(end_rel) = input[i + 15..line_end].find(')') {
                if end_rel > 0 {
                    out.push_str("(Session ID is <SESSION_TOKEN>)");
                    i = i + 15 + end_rel + 1;
                    continue;
                }
            }
        } else if starts_with_ci(b, i, b"new refresh token: \"") {
            let line_end = input[i + 20..].find(['\r', '\n']).map(|p| i + 20 + p).unwrap_or(n);
            if let Some(end_rel) = input[i + 20..line_end].find('"') {
                if end_rel > 0 {
                    out.push_str("new refresh token: \"<TOKEN>\"");
                    i = i + 20 + end_rel + 1;
                    continue;
                }
            }
        } else if starts_with_ci(b, i, b"\"device_code\"") {
            let mut p = i + 13;
            while p < n && (b[p] == b' ' || b[p] == b'\t') {
                p += 1;
            }
            if p < n && b[p] == b':' {
                p += 1;
                while p < n && (b[p] == b' ' || b[p] == b'\t') {
                    p += 1;
                }
                if p < n && b[p] == b'"' {
                    p += 1;
                    let line_end = input[p..].find(['\r', '\n']).map(|e| p + e).unwrap_or(n);
                    if let Some(end_rel) = input[p..line_end].find('"') {
                        if end_rel > 0 {
                            out.push_str(&input[i..p]);
                            out.push_str("<DEVICE_CODE>\"");
                            i = p + end_rel + 1;
                            continue;
                        }
                    }
                }
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn pf_anonymize_log(input: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
    let text = String::from_utf8_lossy(slice);
    *out = PfByteBuffer::from_vec(anonymize_log(&text).into_bytes());
    true
}

pub fn diagnose_crash(input: &str) -> &'static str {
    const MAX_TAIL_BYTES: usize = 128 * 1024;
    let tail = if input.len() > MAX_TAIL_BYTES {
        let mut start = input.len() - MAX_TAIL_BYTES;
        while start < input.len() && !input.is_char_boundary(start) {
            start += 1;
        }
        &input[start..]
    } else {
        input
    };
    let lower = tail.to_ascii_lowercase();
    if lower.contains("unsupportedclassversionerror") || lower.contains("class file version") {
        "java_mismatch|Java version mismatch (UnsupportedClassVersionError). Switch Java version in Settings -> Java."
    } else if lower.contains("java.lang.outofmemoryerror") || lower.contains("outofmemoryerror") {
        "oom|Out of Memory (OutOfMemoryError). Increase Maximum Memory (Xmx) in Settings -> Java."
    } else if lower.contains("missing or unsupported mandatory dependencies") || lower.contains("modloadingexception") || lower.contains("requires mod") {
        "missing_dep|Missing Mod Dependency detected. Install the required dependency mod listed in the log."
    } else if lower.contains("xgameruntime.dll") || lower.contains("mcwinrt.dll") || lower.contains("xcurl.dll") || lower.contains("libhttpclient.gdk.dll") {
        "wine_dll|Missing Wine/MetalSharp/GDK DLL. Re-run Bedrock Runtime Setup or check your Wine prefix."
    } else if lower.contains("-805306369") || lower.contains("0xcfffffff") {
        "exit_alloc|Process exited with -805306369 (hung/force-closed or GPU/native crash). Check drivers or lower render distance."
    } else {
        ""
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_diagnose_crash(input: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() {
        return false;
    }
    let slice = if input.is_null() || len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(input, len) }
    };
    let text = String::from_utf8_lossy(slice);
    let diag = diagnose_crash(&text);
    let bytes = diag.as_bytes().to_vec();
    unsafe {
        *out = PfByteBuffer::from_vec(bytes);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_anonymize_all_rules() {
        let raw = concat!(
            "c:\\users\\Alice\\AppData\\Roaming\\.minecraft\n",
            "User=C:\\Users\\Bob\n",
            "C:/Users/Bob/Desktop/log.txt\n",
            "/home/charlie/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/dave/Library/Application Support\n",
            "(Session ID is token:12345)\n",
            "new refresh token: \"secret-refresh\"\n",
            "\"device_code\":\"dev-123\" and \"device_code\" :  \"dev-456\"\n"
        );
        let expected = concat!(
            "C:\\Users\\********\\AppData\\Roaming\\.minecraft\n",
            "User=C:\\Users\\********\n",
            "C:/Users/********/Desktop/log.txt\n",
            "/home/********/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/********/Library/Application Support\n",
            "(Session ID is <SESSION_TOKEN>)\n",
            "new refresh token: \"<TOKEN>\"\n",
            "\"device_code\":\"<DEVICE_CODE>\" and \"device_code\" :  \"<DEVICE_CODE>\"\n"
        );
        assert_eq!(anonymize_log(raw), expected);
    }

    #[test]
    fn test_diagnose_crash_patterns() {
        assert!(diagnose_crash("java.lang.UnsupportedClassVersionError: class file version 65.0").starts_with("java_mismatch|"));
        assert!(diagnose_crash("java.lang.OutOfMemoryError: Java heap space").starts_with("oom|"));
        assert!(diagnose_crash("ModLoadingException: requires mod fabric-api").starts_with("missing_dep|"));
        assert!(diagnose_crash("Failed to load xgameruntime.dll").starts_with("wine_dll|"));
        assert!(diagnose_crash("Process exited with code -805306369").starts_with("exit_alloc|"));
        assert_eq!(diagnose_crash("Normal game startup log"), "");
    }
}
