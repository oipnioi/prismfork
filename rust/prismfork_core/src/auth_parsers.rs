use serde::{Deserialize, Serialize};

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenResponse {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub error_description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinecraftProfile {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementsResponse {
    #[serde(default)]
    pub items: Vec<EntitlementItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub signature: String,
}

#[no_mangle]
pub unsafe extern "C" fn pf_auth_parse_token(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(parsed) = serde_json::from_slice::<TokenResponse>(slice) else {
            return false;
        };
        if parsed.access_token.is_empty() && parsed.error.is_empty() {
            return false;
        }
        let Ok(bytes) = serde_json::to_vec(&parsed) else { return false };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auth_token_and_profile() {
        let tok: TokenResponse =
            serde_json::from_slice(br#"{"access_token":"abc","expires_in":3600,"token_type":"Bearer"}"#).unwrap();
        assert_eq!(tok.access_token, "abc");
        assert_eq!(tok.expires_in, 3600);
        assert!(serde_json::from_slice::<TokenResponse>(br#"{"expires_in":"bad"}"#).is_err());

        let prof: MinecraftProfile =
            serde_json::from_slice(br#"{"id":"1234","name":"Steve"}"#).unwrap();
        assert_eq!(prof.name, "Steve");
    }
}
