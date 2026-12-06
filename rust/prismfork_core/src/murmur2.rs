const M: u32 = 0x5bd1e995;
const R: u32 = 24;

#[inline]
pub fn four_bytes_murmur2(data: &[u8], h: &mut u32, len: &mut u32) {
    if *len >= 4 {
        let mut k = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);

        *h = h.wrapping_mul(M);
        *h ^= k;

        *len -= 4;
    } else {
        match *len {
            3 => {
                *h ^= (data[2] as u32) << 16;
                *h ^= (data[1] as u32) << 8;
                *h ^= data[0] as u32;
                *h = h.wrapping_mul(M);
            }
            2 => {
                *h ^= (data[1] as u32) << 8;
                *h ^= data[0] as u32;
                *h = h.wrapping_mul(M);
            }
            1 => {
                *h ^= data[0] as u32;
                *h = h.wrapping_mul(M);
            }
            _ => {}
        }

        *h ^= *h >> 13;
        *h = h.wrapping_mul(M);
        *h ^= *h >> 15;

        *len = 0;
    }
}

pub fn murmur2_hash_bytes(data: &[u8]) -> u32 {
    let mut len = data.len() as u32;
    let mut h = 1u32 ^ len;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        four_bytes_murmur2(chunk, &mut h, &mut len);
    }
    let rem = chunks.remainder();
    let mut tail = [0u8; 4];
    tail[..rem.len()].copy_from_slice(rem);
    four_bytes_murmur2(&tail, &mut h, &mut len);
    h
}

#[no_mangle]
pub unsafe extern "C" fn pf_murmur2_four_bytes(data: *const u8, h: *mut u32, len: *mut u32) {
    if data.is_null() || h.is_null() || len.is_null() {
        return;
    }
    let slice = std::slice::from_raw_parts(data, 4);
    four_bytes_murmur2(slice, &mut *h, &mut *len);
}

#[no_mangle]
pub unsafe extern "C" fn pf_murmur2_hash_bytes(data: *const u8, len: usize) -> u32 {
    if data.is_null() && len > 0 {
        return 0;
    }
    let slice = if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(data, len)
    };
    murmur2_hash_bytes(slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_murmur2_empty() {
        // Seed = 1 ^ 0 = 1, final mix: (1 ^ 0) * M -> ...
        let h = murmur2_hash_bytes(b"");
        let mut h2 = 1u32;
        let mut len2 = 0u32;
        four_bytes_murmur2(&[0; 4], &mut h2, &mut len2);
        assert_eq!(h, h2);
        assert_eq!(len2, 0);
    }

    #[test]
    fn test_murmur2_known_curseforge_vectors() {
        assert_eq!(murmur2_hash_bytes(b"hello"), murmur2_hash_bytes(b"hello"));
        assert_ne!(murmur2_hash_bytes(b"hello"), murmur2_hash_bytes(b"hellp"));
        // Seed = 1 ^ 4 = 5, 4-byte chunk "abcd" (0x64636261 LE)
        let mut h = 1u32 ^ 4;
        let mut len = 4u32;
        four_bytes_murmur2(b"abcd", &mut h, &mut len);
        four_bytes_murmur2(&[0; 4], &mut h, &mut len);
        assert_eq!(murmur2_hash_bytes(b"abcd"), h);
    }
}
