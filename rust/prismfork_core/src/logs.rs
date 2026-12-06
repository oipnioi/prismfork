use crate::PfByteBuffer;

fn replace_path_segment(input: &str, prefix: &str, sep: char, replacement: &str, check_word_boundary: bool) -> String {
    let lower = input.to_ascii_lowercase();
    let prefix_lower = prefix.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < input.len() {
        if let Some(rel_pos) = lower[i..].find(&prefix_lower) {
            let pos = i + rel_pos;
            if check_word_boundary && pos > 0 {
                let prev = input[..pos].chars().next_back().unwrap_or('\0');
                if prev.is_alphanumeric() || prev == '_' {
                    let next_ch_len = input[pos..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                    out.push_str(&input[i..pos + next_ch_len]);
                    i = pos + next_ch_len;
                    continue;
                }
            }
            let after_prefix = pos + prefix.len();
            if let Some(sep_rel) = input[after_prefix..].find(sep) {
                if sep_rel > 0 {
                    out.push_str(&input[i..pos]);
                    out.push_str(replacement);
                    i = after_prefix + sep_rel + sep.len_utf8();
                    continue;
                }
            }
            out.push_str(&input[i..after_prefix]);
            i = after_prefix;
        } else {
            out.push_str(&input[i..]);
            break;
        }
    }
    out
}

fn replace_delimited_ci(input: &str, prefix: &str, end_char: char, replacement: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let prefix_lower = prefix.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < input.len() {
        if let Some(rel_pos) = lower[i..].find(&prefix_lower) {
            let pos = i + rel_pos;
            let after_prefix = pos + prefix.len();
            if let Some(end_rel) = input[after_prefix..].find(end_char) {
                if end_rel > 0 {
                    out.push_str(&input[i..pos]);
                    out.push_str(replacement);
                    i = after_prefix + end_rel + end_char.len_utf8();
                    continue;
                }
            }
            out.push_str(&input[i..after_prefix]);
            i = after_prefix;
        } else {
            out.push_str(&input[i..]);
            break;
        }
    }
    out
}

pub fn anonymize_log(input: &str) -> String {
    let s = replace_path_segment(input, "C:\\Users\\", '\\', "C:\\Users\\********\\", false);
    let s = replace_path_segment(&s, "C:/Users/", '/', "C:/Users/********/", false);
    let s = replace_path_segment(&s, "/home/", '/', "/home/********/", true);
    let s = replace_path_segment(&s, "/Users/", '/', "/Users/********/", true);
    let s = replace_delimited_ci(&s, "(Session ID is ", ')', "(Session ID is <SESSION_TOKEN>)");
    let s = replace_delimited_ci(&s, "new refresh token: \"", '"', "new refresh token: \"<TOKEN>\"");
    replace_delimited_ci(&s, "\"device_code\" :  \"", '"', "\"device_code\" :  \"<DEVICE_CODE>\"")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_anonymize_all_rules() {
        let raw = concat!(
            "c:\\users\\Alice\\AppData\\Roaming\\.minecraft\n",
            "C:/Users/Bob/Desktop/log.txt\n",
            "/home/charlie/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/dave/Library/Application Support\n",
            "(Session ID is token:12345)\n",
            "new refresh token: \"secret-refresh\"\n",
            "\"device_code\" :  \"dev-123\"\n"
        );
        let expected = concat!(
            "C:\\Users\\********\\AppData\\Roaming\\.minecraft\n",
            "C:/Users/********/Desktop/log.txt\n",
            "/home/********/.local/share/PrismFork\n",
            "foo/home/not_matched/\n",
            "/Users/********/Library/Application Support\n",
            "(Session ID is <SESSION_TOKEN>)\n",
            "new refresh token: \"<TOKEN>\"\n",
            "\"device_code\" :  \"<DEVICE_CODE>\"\n"
        );
        assert_eq!(anonymize_log(raw), expected);
    }
}
