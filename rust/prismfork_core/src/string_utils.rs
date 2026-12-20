use std::cmp::Ordering;

use crate::{catch_ffi, PfByteBuffer};

pub fn natural_compare(a: &str, b: &str, case_sensitive: bool) -> Ordering {
    let ab: Vec<char> = if case_sensitive {
        a.chars().collect()
    } else {
        a.to_lowercase().chars().collect()
    };
    let bb: Vec<char> = if case_sensitive {
        b.chars().collect()
    } else {
        b.to_lowercase().chars().collect()
    };
    let (mut i, mut j) = (0, 0);
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let si = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na: String = ab[si..i].iter().collect();
            let nb: String = bb[sj..j].iter().collect();
            let ta = na.trim_start_matches('0');
            let tb = nb.trim_start_matches('0');
            let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ord = ab[i].cmp(&bb[j]);
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    (i < ab.len()).cmp(&(j < bb.len()))
}

pub fn human_readable_file_size(bytes: f64, use_si: bool, decimals: usize) -> String {
    let units = if use_si {
        ["KB", "MB", "GB", "TB"]
    } else {
        ["KiB", "MiB", "GiB", "TiB"]
    };
    let scale = if use_si { 1000.0 } else { 1024.0 };
    let mut val = bytes / scale;
    let mut u = 0;
    let factor = 10f64.powi(decimals as i32);
    while (val.abs() * factor).round() / factor >= scale && u < units.len() - 1 {
        val /= scale;
        u += 1;
    }
    format!("{val:.decimals$} {}", units[u])
}

pub fn html_list_patch(html: &str) -> String {
    let mut out = html.to_string();
    for tag in ["<ul", "<ol", "<li"] {
        let mut res = String::with_capacity(out.len());
        let mut pos = 0;
        while let Some(rel) = out[pos..].find(tag) {
            let abs = pos + rel;
            res.push_str(&out[pos..abs]);
            res.push_str(tag);
            pos = abs + tag.len();
        }
        res.push_str(&out[pos..]);
        out = res;
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn pf_natural_compare(
    a: *const u8,
    a_len: usize,
    b: *const u8,
    b_len: usize,
    case_sensitive: bool,
    out_cmp: *mut i32,
) -> bool {
    catch_ffi(|| {
        if out_cmp.is_null() || (a.is_null() && a_len > 0) || (b.is_null() && b_len > 0) {
            return false;
        }
        let sa = if a_len == 0 { &[] } else { std::slice::from_raw_parts(a, a_len) };
        let sb = if b_len == 0 { &[] } else { std::slice::from_raw_parts(b, b_len) };
        let (Ok(va), Ok(vb)) = (std::str::from_utf8(sa), std::str::from_utf8(sb)) else {
            return false;
        };
        *out_cmp = match natural_compare(va, vb, case_sensitive) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        };
        true
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_human_readable_file_size(
    bytes: f64,
    use_si: bool,
    decimals: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() {
            return false;
        }
        let s = human_readable_file_size(bytes, use_si, decimals);
        *out = PfByteBuffer::from_vec(s.into_bytes());
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_natural_compare() {
        assert_eq!(natural_compare("mod2.jar", "mod10.jar", false), Ordering::Less);
        assert_eq!(natural_compare("Mod02", "mod2", false), Ordering::Equal);
    }

    #[test]
    fn test_human_readable_file_size() {
        assert_eq!(human_readable_file_size(1000.0, true, 1), "1.0 KB");
        assert_eq!(human_readable_file_size(1024.0, false, 1), "1.0 KiB");
    }
}
