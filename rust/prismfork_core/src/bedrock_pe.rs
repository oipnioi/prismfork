use std::panic::catch_unwind;

const IMAGE_DOS_SIGNATURE: u16 = 0x5A4D; // "MZ"
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550; // "PE\0\0"
const IMAGE_FILE_DLL: u16 = 0x2000;

/// Reads the PE COFF Machine field from a byte slice if it is a valid PE DLL.
/// Returns `Some(machine)` on success, `None` otherwise.
pub fn read_pe_machine(bytes: &[u8]) -> Option<u16> {
    if bytes.len() < 0x40 {
        return None;
    }
    let dos_sig = u16::from_le_bytes([bytes[0], bytes[1]]);
    if dos_sig != IMAGE_DOS_SIGNATURE {
        return None;
    }
    let e_lfanew = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    let coff_end = e_lfanew.checked_add(24)?;
    if coff_end > bytes.len() {
        return None;
    }
    let nt_sig = u32::from_le_bytes([
        bytes[e_lfanew],
        bytes[e_lfanew + 1],
        bytes[e_lfanew + 2],
        bytes[e_lfanew + 3],
    ]);
    if nt_sig != IMAGE_NT_SIGNATURE {
        return None;
    }
    let machine = u16::from_le_bytes([bytes[e_lfanew + 4], bytes[e_lfanew + 5]]);
    let characteristics = u16::from_le_bytes([bytes[e_lfanew + 22], bytes[e_lfanew + 23]]);
    if (characteristics & IMAGE_FILE_DLL) == 0 {
        return None;
    }
    Some(machine)
}

#[no_mangle]
pub unsafe extern "C" fn pf_bedrock_read_pe_machine(
    data: *const u8,
    len: usize,
    out_machine: *mut u16,
) -> bool {
    if out_machine.is_null() || (data.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(data, len)
    };
    match catch_unwind(|| read_pe_machine(slice)) {
        Ok(Some(m)) => {
            *out_machine = m;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_fake_pe(machine: u16, characteristics: u16) -> Vec<u8> {
        let mut buf = vec![0u8; 0x80];
        buf[0..2].copy_from_slice(&IMAGE_DOS_SIGNATURE.to_le_bytes());
        buf[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        buf[0x40..0x44].copy_from_slice(&IMAGE_NT_SIGNATURE.to_le_bytes());
        buf[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
        buf[0x56..0x58].copy_from_slice(&characteristics.to_le_bytes());
        buf
    }

    #[test]
    fn test_read_pe_machine_dll_x64() {
        let data = make_fake_pe(0x8664, IMAGE_FILE_DLL);
        assert_eq!(read_pe_machine(&data), Some(0x8664));
    }

    #[test]
    fn test_read_pe_machine_rejects_non_dll() {
        let data = make_fake_pe(0x8664, 0);
        assert_eq!(read_pe_machine(&data), None);
    }

    #[test]
    fn test_read_pe_machine_rejects_truncated() {
        assert_eq!(read_pe_machine(&[0u8; 16]), None);
    }
}
