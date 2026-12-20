use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

use crate::PfByteBuffer;

const MAX_GZIP_OUTPUT_BYTES: u64 = 128 * 1024 * 1024;

pub fn gzip_unzip(input: &[u8]) -> Option<Vec<u8>> {
    if input.is_empty() {
        return Some(Vec::new());
    }
    let decoder = GzDecoder::new(input);
    let mut limited = decoder.take(MAX_GZIP_OUTPUT_BYTES + 1);
    let mut out = Vec::new();
    limited.read_to_end(&mut out).ok()?;
    if out.len() as u64 > MAX_GZIP_OUTPUT_BYTES {
        return None;
    }
    Some(out)
}

pub fn gzip_zip(input: &[u8]) -> Option<Vec<u8>> {
    if input.is_empty() {
        return Some(Vec::new());
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(input).ok()?;
    encoder.finish().ok()
}

#[no_mangle]
pub unsafe extern "C" fn pf_gzip_unzip(data: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (data.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(data, len) };
        match gzip_unzip(slice) {
            Some(vec) => {
                *out = PfByteBuffer::from_vec(vec);
                true
            }
            None => false,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_gzip_zip(data: *const u8, len: usize, out: *mut PfByteBuffer) -> bool {
    if out.is_null() || (data.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(data, len) };
        match gzip_zip(slice) {
            Some(vec) => {
                *out = PfByteBuffer::from_vec(vec);
                true
            }
            None => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gzip_roundtrip() {
        let original = b"PrismFork gzip roundtrip test payload 1234567890!";
        let compressed = gzip_zip(original).expect("zip should succeed");
        assert!(!compressed.is_empty());
        let decompressed = gzip_unzip(&compressed).expect("unzip should succeed");
        assert_eq!(decompressed, original);
    }

    #[test]
    fn test_gzip_empty_and_invalid() {
        assert_eq!(gzip_zip(b"").unwrap(), b"");
        assert_eq!(gzip_unzip(b"").unwrap(), b"");
        assert!(gzip_unzip(b"not-a-gzip-stream").is_none());
    }

    #[test]
    fn test_gzip_rejects_over_128_mib() {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..129 {
            encoder.write_all(&chunk).expect("write chunk");
        }
        let bomb = encoder.finish().expect("finish gzip");
        assert!(gzip_unzip(&bomb).is_none());
    }
}
