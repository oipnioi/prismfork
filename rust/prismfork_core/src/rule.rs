use serde::{Deserialize, Serialize};

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleOs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftRule {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<RuleOs>,
}

#[no_mangle]
pub unsafe extern "C" fn pf_rule_normalize_json(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(rule) = serde_json::from_slice::<MinecraftRule>(slice) else {
            return false;
        };
        let Ok(bytes) = serde_json::to_vec(&rule) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rule_roundtrip() {
        let raw = br#"{"action":"allow","os":{"name":"osx","arch":"arm64"}}"#;
        let rule: MinecraftRule = serde_json::from_slice(raw).unwrap();
        assert_eq!(rule.action, "allow");
        assert_eq!(rule.os.as_ref().unwrap().name.as_deref(), Some("osx"));
        let back = serde_json::to_vec(&rule).unwrap();
        assert_eq!(serde_json::from_slice::<MinecraftRule>(&back).unwrap(), rule);
    }
}
