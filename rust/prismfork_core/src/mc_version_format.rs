use serde::{Deserialize, Serialize};

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetIndexRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McVersionSummary {
    #[serde(default)]
    pub id: String,
    #[serde(default, rename = "mainClass")]
    pub main_class: String,
    #[serde(default, rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub libraries: Vec<serde_json::Value>,
}

#[no_mangle]
pub unsafe extern "C" fn pf_mc_version_parse_summary(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(summary) = serde_json::from_slice::<McVersionSummary>(slice) else {
            return false;
        };
        if summary.id.trim().is_empty() {
            return false;
        }
        let Ok(bytes) = serde_json::to_vec(&summary) else { return false };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mc_version_summary() {
        let raw = br#"{"id":"1.21.4","mainClass":"net.minecraft.client.main.Main","assetIndex":{"id":"19","size":123},"libraries":[]}"#;
        let s: McVersionSummary = serde_json::from_slice(raw).unwrap();
        assert_eq!(s.id, "1.21.4");
        assert_eq!(s.asset_index.unwrap().id, "19");
    }

    #[test]
    fn test_mc_version_rejects_malformed() {
        assert!(serde_json::from_slice::<McVersionSummary>(br#"{"libraries":42}"#).is_err());
    }
}
