use std::net::Ipv6Addr;

use crate::PfByteBuffer;

fn starts_with_ci(haystack: &[u8], pos: usize, needle: &[u8]) -> bool {
    pos + needle.len() <= haystack.len() && haystack[pos..pos + needle.len()].eq_ignore_ascii_case(needle)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn ends_with_ci(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack[haystack.len() - needle.len()..].eq_ignore_ascii_case(needle)
}

// IPv4/IPv6/drive-agnostic path redaction rules adapted from Modrinth App
// packages/app-lib/src/util/redactions.rs (GPL-3.0-only) / mclogs (MIT).
fn try_match_ipv4(b: &[u8], i: usize) -> Option<(usize, bool)> {
    if !b[i].is_ascii_digit() {
        return None;
    }
    let before = &b[..i];
    if before.last().is_some_and(|&c| is_word_byte(c) || c == b'-')
        || (before.len() >= 2 && before[before.len() - 1] == b'.' && before[before.len() - 2].is_ascii_digit())
        || ends_with_ci(before, b"version ")
        || ends_with_ci(before, b"version: ")
    {
        return None;
    }

    let mut pos = i;
    let mut octets = [0u8; 4];
    for idx in 0..4 {
        let start = pos;
        while pos < b.len() && b[pos].is_ascii_digit() && pos - start < 3 {
            pos += 1;
        }
        if pos == start {
            return None;
        }
        let s = std::str::from_utf8(&b[start..pos]).ok()?;
        octets[idx] = s.parse::<u8>().ok()?;
        if idx < 3 {
            if pos >= b.len() || b[pos] != b'.' {
                return None;
            }
            pos += 1;
        }
    }

    if b.get(pos).is_some_and(u8::is_ascii_digit)
        || (b.get(pos) == Some(&b'.') && b.get(pos + 1).is_some_and(u8::is_ascii_digit))
    {
        return None;
    }

    let exempt = matches!(
        octets,
        [127, ..]
            | [0, 0, 0, 0]
            | [1, 0 | 1, 0 | 1, 1]
            | [8, 8, 8 | 4, 8 | 4]
    );
    Some((pos, !exempt))
}

fn try_match_ipv6(b: &[u8], i: usize) -> Option<(usize, bool)> {
    if !(b[i].is_ascii_hexdigit() || b[i] == b':') {
        return None;
    }
    if i > 0 && is_word_byte(b[i - 1]) {
        return None;
    }

    let mut addr_end = i;
    let mut colons = 0usize;
    while addr_end < b.len() {
        let c = b[addr_end];
        if c == b':' {
            colons += 1;
            addr_end += 1;
        } else if c.is_ascii_hexdigit() || c == b'.' {
            addr_end += 1;
        } else {
            break;
        }
    }
    while addr_end > i && b[addr_end - 1] == b'.' {
        addr_end -= 1;
    }
    if colons < 2 || addr_end <= i {
        return None;
    }

    let mut full_end = addr_end;
    if b.get(full_end) == Some(&b'%') {
        let zone_start = full_end + 1;
        let mut z = zone_start;
        while z < b.len() && (b[z].is_ascii_alphanumeric() || b[z] == b'_' || b[z] == b'-') {
            z += 1;
        }
        if z > zone_start {
            full_end = z;
        }
    }
    if b.get(full_end).is_some_and(|&c| is_word_byte(c)) {
        return None;
    }

    let addr_str = std::str::from_utf8(&b[i..addr_end]).ok()?;
    let addr = addr_str.parse::<Ipv6Addr>().ok()?;
    let exempt = addr.is_loopback() || addr.is_unspecified();
    Some((full_end, !exempt))
}

fn scan_username_end(b: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < b.len() && !matches!(b[end], b'\\' | b'/' | b' ' | b'\t' | b'"' | b'\'' | b'\r' | b'\n') {
        end += 1;
    }
    end
}

pub fn anonymize_log(input: &str) -> String {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;

    while i < n {
        if i + 2 < n
            && b[i].is_ascii_alphabetic()
            && b[i + 1] == b':'
            && (i == 0 || !is_word_byte(b[i - 1]))
        {
            let drive = b[i].to_ascii_uppercase() as char;
            if starts_with_ci(b, i + 2, b"\\\\Users\\\\") {
                let start = i + 11;
                let end = scan_username_end(b, start);
                if end > start {
                    out.push(drive);
                    out.push_str(":\\\\Users\\\\********");
                    if starts_with_ci(b, end, b"\\\\") {
                        out.push_str("\\\\");
                        i = end + 2;
                    } else {
                        i = end;
                    }
                    continue;
                }
            } else if starts_with_ci(b, i + 2, b"\\Users\\") {
                let start = i + 9;
                let end = scan_username_end(b, start);
                if end > start {
                    out.push(drive);
                    out.push_str(":\\Users\\********");
                    if end < n && b[end] == b'\\' {
                        out.push('\\');
                        i = end + 1;
                    } else {
                        i = end;
                    }
                    continue;
                }
            } else if starts_with_ci(b, i + 2, b"/Users/") {
                let start = i + 9;
                let end = scan_username_end(b, start);
                if end > start {
                    out.push(drive);
                    out.push_str(":/Users/********");
                    if end < n && b[end] == b'/' {
                        out.push('/');
                        i = end + 1;
                    } else {
                        i = end;
                    }
                    continue;
                }
            }
        }

        if (starts_with_ci(b, i, b"/home/") || starts_with_ci(b, i, b"/Users/"))
            && (i == 0 || !is_word_byte(b[i - 1]))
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
        } else if let Some((end, redact)) = try_match_ipv4(b, i) {
            if redact {
                out.push_str("<IPV4_ADDRESS>");
            } else {
                out.push_str(&input[i..end]);
            }
            i = end;
            continue;
        } else if let Some((end, redact)) = try_match_ipv6(b, i) {
            if redact {
                out.push_str("<IPV6_ADDRESS>");
            } else {
                out.push_str(&input[i..end]);
            }
            i = end;
            continue;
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
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let text = String::from_utf8_lossy(slice);
        *out = PfByteBuffer::from_vec(anonymize_log(&text).into_bytes());
        true
    })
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
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 {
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
    })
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
            "{\"path\":\"D:\\\\Users\\\\Steve\\\\x.jar\"}\n",
            "E:/Users/Alex/Games\n",
            "/home/charlie/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/dave/Library/Application Support\n",
            "USERNAME=steve PATH=x\n",
            "Authorization: Bearer abc.def\n",
            "XBL3.0 x=123;eyJ\n",
            "--accessToken eyJ.abc.def --version 1.21\n",
            "{\"authToken\":\"abc\",\"refreshToken\":\"def\"}\n",
            "(Session ID is token:12345)\n",
            "new refresh token: \"secret-refresh\"\n",
            "\"device_code\":\"dev-123\" and \"device_code\" :  \"dev-456\"\n"
        );
        let expected = concat!(
            "C:\\Users\\********\\AppData\\Roaming\\.minecraft\n",
            "User=C:\\Users\\********\n",
            "C:/Users/********/Desktop/log.txt\n",
            "{\"path\":\"D:\\\\Users\\\\********\\\\x.jar\"}\n",
            "E:/Users/********/Games\n",
            "/home/********/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/********/Library/Application Support\n",
            "USERNAME=******** PATH=x\n",
            "Authorization: Bearer <TOKEN>\n",
            "XBL3.0 x=<TOKEN>\n",
            "--accessToken <TOKEN> --version 1.21\n",
            "{\"authToken\":\"<TOKEN>\",\"refreshToken\":\"<TOKEN>\"}\n",
            "(Session ID is <SESSION_TOKEN>)\n",
            "new refresh token: \"<TOKEN>\"\n",
            "\"device_code\":\"<DEVICE_CODE>\" and \"device_code\" :  \"<DEVICE_CODE>\"\n"
        );
        assert_eq!(anonymize_log(raw), expected);
    }

    #[test]
    fn test_anonymize_ips_and_exemptions() {
        assert_eq!(anonymize_log("Joined 203.0.113.7:25565"), "Joined <IPV4_ADDRESS>:25565");
        assert_eq!(anonymize_log("Connecting to 192.168.1.20, 25565"), "Connecting to <IPV4_ADDRESS>, 25565");
        assert_eq!(anonymize_log("Connecting to [2001:db8::1]:25565"), "Connecting to [<IPV6_ADDRESS>]:25565");
        assert_eq!(anonymize_log("Address fe80::1%eth0 is up"), "Address <IPV6_ADDRESS> is up");

        for keep in [
            "Bound to 127.0.0.1:25565",
            "Listening on 0.0.0.0",
            "Resolver 1.1.1.1 and 8.8.4.4",
            "Loaded version 1.2.3.4",
            "Loaded version: 1.2.3.4",
            "Loaded mod-1.20.1.2",
            "Loaded v1.2.3.4",
            "Value 1.2.3.45678",
            "Loaded file/Pack Demo 1.2.3.4.6.zip",
            "Bound to ::1",
            "Listening on ::",
            "[12:34:56] [Server thread/INFO]: Done",
            "Caused by: java.lang.Exception",
        ] {
            assert_eq!(anonymize_log(keep), keep);
        }

        let once = anonymize_log(r"D:\Users\Steve\x --accessToken abc 10.0.0.5 [2001:db8::1]");
        assert_eq!(anonymize_log(&once), once);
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
