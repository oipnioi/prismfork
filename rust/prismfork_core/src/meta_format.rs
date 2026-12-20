use serde::{Deserialize, Serialize};

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaRequire {
    pub uid: String,
    #[serde(default)]
    pub equals: Option<String>,
    #[serde(default)]
    pub suggests: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaPackage {
    pub uid: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaIndex {
    #[serde(default, rename = "formatVersion")]
    pub format_version: u32,
    #[serde(default)]
    pub packages: Vec<MetaPackage>,
}

#[no_mangle]
pub unsafe extern "C" fn pf_meta_parse_index(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(index) = serde_json::from_slice::<MetaIndex>(slice) else {
            return false;
        };
        let Ok(bytes) = serde_json::to_vec(&index) else { return false };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_meta_index_parse() {
        let raw = br#"{"formatVersion":1,"packages":[{"uid":"net.minecraft","name":"Minecraft","sha256":"abc"}]}"#;
        let idx: MetaIndex = serde_json::from_slice(raw).unwrap();
        assert_eq!(idx.format_version, 1);
        assert_eq!(idx.packages.len(), 1);
        assert_eq!(idx.packages[0].uid, "net.minecraft");
    }

    #[test]
    fn test_meta_index_rejects_malformed() {
        assert!(serde_json::from_slice::<MetaIndex>(br#"{"packages":"nope"}"#).is_err());
    }
}
