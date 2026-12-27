// SPDX-License-Identifier: GPL-3.0-only
//! Full Microsoft OAuth (RFC 8628 device code) -> Xbox Live -> XSTS ->
//! Minecraft Services authentication chain (HTTPS-only, zero hardcoded secrets).

use crate::meta::http_client;
use crate::secrets::MsaSessionSecrets;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use uuid::Uuid;

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/launcher/login";
const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/license";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MC_RELYING_PARTY: &str = "rp://api.minecraftservices.com/";
const MSA_SCOPE: &str = "XboxLive.SignIn XboxLive.offline_access";

#[derive(Debug, Error)]
pub enum MsaAuthError {
    #[error("No Microsoft OAuth Client ID configured. Set PRISMFORK_MSA_CLIENT_ID or configure it in Accounts settings.")]
    MissingClientId,
    #[error("HTTP request failed: {0}")]
    Http(String),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("Invalid response payload: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCodeResponse {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

#[derive(Clone)]
pub struct MsaTokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
}

impl std::fmt::Debug for MsaTokenResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MsaTokenResponse")
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &"[REDACTED]")
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub enum DevicePollResult {
    Pending,
    SlowDown,
    Authorized(MsaTokenResponse),
    Expired,
    Declined,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XToken {
    pub token: String,
    pub uhs: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McLoginToken {
    pub access_token: String,
    pub expires_in: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McEntitlements {
    pub can_play_minecraft: bool,
    pub owns_minecraft: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McProfile {
    pub id: String,
    pub name: String,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaAuthResult {
    pub username: String,
    pub uuid: Option<String>,
    pub skin_url: Option<String>,
    pub cape_url: Option<String>,
    pub owns_minecraft: bool,
}

/// Reads the Microsoft OAuth Client ID from `PRISMFORK_MSA_CLIENT_ID`.
pub fn client_id_from_env() -> Option<String> {
    std::env::var("PRISMFORK_MSA_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Resolves Client ID with environment variable taking precedence over settings.
pub fn resolve_client_id(setting_override: Option<&str>) -> Option<String> {
    if let Some(env_id) = client_id_from_env() {
        return Some(env_id);
    }
    setting_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub fn map_xsts_error(code: i64) -> String {
    match code {
        2148916233 => "This Microsoft account does not have an Xbox Live profile.".to_string(),
        2148916235 => "Xbox Live is not available in your country/region.".to_string(),
        2148916238 => "This Microsoft account is underaged and is not linked to a family.".to_string(),
        2148916236 => "This Microsoft account requires proof of age on login.live.com.".to_string(),
        2148916237 => "This Microsoft account has reached its Xbox playtime limit.".to_string(),
        2148916227 => "This Microsoft account is banned from Xbox Live.".to_string(),
        2148916229 => "This Microsoft account is restricted by family/guardian settings.".to_string(),
        2148916234 => "This Microsoft account has not accepted Xbox Terms of Service.".to_string(),
        other => format!("XSTS authentication failed with error code {other}."),
    }
}

fn upgrade_texture_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("http://textures.minecraft.net") {
        format!("https://textures.minecraft.net{rest}")
    } else {
        url.to_string()
    }
}

pub fn parse_x_token_response(bytes: &[u8]) -> Result<XToken, MsaAuthError> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| MsaAuthError::Parse(e.to_string()))?;
    let token = doc
        .get("Token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MsaAuthError::Parse("Missing Xbox Token field".to_string()))?
        .to_string();

    let xui = doc
        .get("DisplayClaims")
        .and_then(|c| c.get("xui"))
        .and_then(Value::as_array)
        .ok_or_else(|| MsaAuthError::Parse("Missing DisplayClaims.xui array".to_string()))?;

    let uhs = xui
        .iter()
        .find_map(|item| item.get("uhs").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MsaAuthError::Parse("Missing xui.uhs claim".to_string()))?
        .to_string();

    Ok(XToken { token, uhs })
}

pub fn parse_xsts_error_response(bytes: &[u8]) -> Option<String> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    let xerr = doc.get("XErr").and_then(Value::as_i64)?;
    Some(map_xsts_error(xerr))
}

pub fn parse_mc_login_response(bytes: &[u8]) -> Result<McLoginToken, MsaAuthError> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| MsaAuthError::Parse(e.to_string()))?;
    let access_token = doc
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MsaAuthError::Parse("Missing Minecraft access_token".to_string()))?
        .to_string();
    let expires_in = doc
        .get("expires_in")
        .and_then(Value::as_i64)
        .unwrap_or(86400);
    Ok(McLoginToken {
        access_token,
        expires_in,
    })
}

pub fn parse_entitlements_response(bytes: &[u8]) -> McEntitlements {
    let doc: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(_) => return McEntitlements::default(),
    };
    let mut out = McEntitlements::default();
    if let Some(items) = doc.get("items").and_then(Value::as_array) {
        for item in items {
            match item.get("name").and_then(Value::as_str) {
                Some("game_minecraft") => out.can_play_minecraft = true,
                Some("product_minecraft") => out.owns_minecraft = true,
                _ => {}
            }
        }
    }
    out
}

pub fn parse_mc_profile_response(bytes: &[u8]) -> Result<McProfile, MsaAuthError> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|e| MsaAuthError::Parse(e.to_string()))?;
    let id = doc
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MsaAuthError::Parse("Missing profile id".to_string()))?
        .to_string();
    let name = doc
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| MsaAuthError::Parse("Missing profile name".to_string()))?
        .to_string();

    let skin_url = doc
        .get("skins")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|s| s.get("state").and_then(Value::as_str) == Some("ACTIVE"))
                .and_then(|s| s.get("url").and_then(Value::as_str))
        })
        .map(upgrade_texture_url);

    let cape_url = doc
        .get("capes")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|c| c.get("state").and_then(Value::as_str) == Some("ACTIVE"))
                .and_then(|c| c.get("url").and_then(Value::as_str))
        })
        .map(upgrade_texture_url);

    Ok(McProfile {
        id,
        name,
        skin_url,
        cape_url,
    })
}

pub fn parse_device_poll_body(status_ok: bool, bytes: &[u8]) -> DevicePollResult {
    let doc: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(e) => return DevicePollResult::Failed(format!("Invalid token response: {e}")),
    };

    if let Some(err) = doc.get("error").and_then(Value::as_str) {
        return match err {
            "authorization_pending" => DevicePollResult::Pending,
            "slow_down" => DevicePollResult::SlowDown,
            "expired_token" => DevicePollResult::Expired,
            "authorization_declined" | "access_denied" => DevicePollResult::Declined,
            _ => {
                let desc = doc
                    .get("error_description")
                    .and_then(Value::as_str)
                    .unwrap_or(err);
                DevicePollResult::Failed(desc.to_string())
            }
        };
    }

    if !status_ok {
        return DevicePollResult::Failed("Microsoft token endpoint returned an error.".to_string());
    }

    let access_token = doc.get("access_token").and_then(Value::as_str).unwrap_or("");
    let refresh_token = doc.get("refresh_token").and_then(Value::as_str).unwrap_or("");
    if access_token.is_empty() {
        return DevicePollResult::Failed("Missing access_token in Microsoft response.".to_string());
    }
    let expires_in = doc.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);

    DevicePollResult::Authorized(MsaTokenResponse {
        access_token: access_token.to_string(),
        refresh_token: refresh_token.to_string(),
        expires_in,
    })
}

pub async fn request_device_code(client_id: &str) -> Result<DeviceCodeResponse, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let resp = client
        .post(DEVICE_CODE_URL)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id), ("scope", MSA_SCOPE)])
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    if !status.is_success() {
        let msg = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| {
                v.get("error_description")
                    .or_else(|| v.get("error"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            })
            .unwrap_or_else(|| format!("Device code request failed (HTTP {})", status.as_u16()));
        return Err(MsaAuthError::Auth(msg));
    }

    let parsed = serde_json::from_slice::<DeviceCodeResponse>(&body)
        .map_err(|e| MsaAuthError::Parse(e.to_string()))?;
    if !parsed.verification_uri.starts_with("https://") {
        return Err(MsaAuthError::Parse(
            "Verification URI must use HTTPS.".to_string(),
        ));
    }
    Ok(parsed)
}

pub async fn poll_device_code_token(
    client_id: &str,
    device_code: &str,
) -> Result<DevicePollResult, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let resp = client
        .post(TOKEN_URL)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", device_code),
        ])
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let ok = resp.status().is_success();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    Ok(parse_device_poll_body(ok, &body))
}

pub async fn refresh_msa_token(
    client_id: &str,
    refresh_token: &str,
) -> Result<MsaTokenResponse, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let resp = client
        .post(TOKEN_URL)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", MSA_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let ok = resp.status().is_success();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    match parse_device_poll_body(ok, &body) {
        DevicePollResult::Authorized(tok) => Ok(tok),
        DevicePollResult::Failed(msg) => Err(MsaAuthError::Auth(msg)),
        other => Err(MsaAuthError::Auth(format!("Token refresh failed: {other:?}"))),
    }
}

pub async fn authenticate_xbox_live(msa_access_token: &str) -> Result<XToken, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let payload = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={msa_access_token}"),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });

    let resp = client
        .post(XBL_AUTH_URL)
        .header("Accept", "application/json")
        .header("x-xbl-contract-version", "1")
        .json(&payload)
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    if !status.is_success() {
        return Err(MsaAuthError::Auth(format!(
            "Xbox Live authentication failed (HTTP {})",
            status.as_u16()
        )));
    }
    parse_x_token_response(&body)
}

pub async fn authorize_xsts(user_token: &XToken) -> Result<XToken, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let payload = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [user_token.token],
        },
        "RelyingParty": MC_RELYING_PARTY,
        "TokenType": "JWT",
    });

    let resp = client
        .post(XSTS_AUTH_URL)
        .header("Accept", "application/json")
        .header("x-xbl-contract-version", "1")
        .json(&payload)
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    if !status.is_success() {
        let msg = parse_xsts_error_response(&body)
            .unwrap_or_else(|| format!("XSTS authorization failed (HTTP {})", status.as_u16()));
        return Err(MsaAuthError::Auth(msg));
    }

    let xsts = parse_x_token_response(&body)?;
    if xsts.uhs != user_token.uhs {
        return Err(MsaAuthError::Auth(
            "Xbox authorization returned mismatched user hash.".to_string(),
        ));
    }
    Ok(xsts)
}

pub async fn login_minecraft_services(xsts: &XToken) -> Result<McLoginToken, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let payload = json!({
        "xtoken": format!("XBL3.0 x={};{}", xsts.uhs, xsts.token),
        "platform": "PC_LAUNCHER",
    });

    let resp = client
        .post(MC_LOGIN_URL)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    if !status.is_success() {
        return Err(MsaAuthError::Auth(format!(
            "Minecraft login failed (HTTP {})",
            status.as_u16()
        )));
    }
    parse_mc_login_response(&body)
}

pub async fn fetch_entitlements(mc_access_token: &str) -> McEntitlements {
    let client = match http_client() {
        Ok(c) => c,
        Err(_) => return McEntitlements::default(),
    };
    let req_id = Uuid::new_v4();
    let url = format!("{MC_ENTITLEMENTS_URL}?requestId={req_id}");
    let resp = match client
        .get(url)
        .header("Accept", "application/json")
        .bearer_auth(mc_access_token)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return McEntitlements::default(),
    };
    match resp.bytes().await {
        Ok(bytes) => parse_entitlements_response(&bytes),
        Err(_) => McEntitlements::default(),
    }
}

pub async fn fetch_minecraft_profile(
    mc_access_token: &str,
) -> Result<Option<McProfile>, MsaAuthError> {
    let client = http_client().map_err(|e| MsaAuthError::Http(e.to_string()))?;
    let resp = client
        .get(MC_PROFILE_URL)
        .header("Accept", "application/json")
        .bearer_auth(mc_access_token)
        .send()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| MsaAuthError::Http(e.to_string()))?;
    if !status.is_success() {
        return Err(MsaAuthError::Auth(format!(
            "Failed to fetch Minecraft profile (HTTP {})",
            status.as_u16()
        )));
    }
    parse_mc_profile_response(&body).map(Some)
}

/// Runs Xbox Live -> XSTS -> Minecraft login -> Entitlements -> Profile from an MSA token.
pub async fn complete_msa_login(
    client_id: &str,
    msa_tokens: MsaTokenResponse,
) -> Result<(MsaSessionSecrets, MsaAuthResult), MsaAuthError> {
    let xbl = authenticate_xbox_live(&msa_tokens.access_token).await?;
    let xsts = authorize_xsts(&xbl).await?;
    let mc_token = login_minecraft_services(&xsts).await?;
    let entitlements = fetch_entitlements(&mc_token.access_token).await;
    let profile = fetch_minecraft_profile(&mc_token.access_token).await?;

    let now = chrono::Utc::now().timestamp();
    let secrets = MsaSessionSecrets {
        msa_client_id: client_id.to_string(),
        msa_access_token: msa_tokens.access_token,
        msa_refresh_token: msa_tokens.refresh_token,
        mc_access_token: mc_token.access_token,
        mc_expires_at: now + mc_token.expires_in.max(0),
    };

    let summary = match profile {
        Some(p) => MsaAuthResult {
            username: p.name,
            uuid: Some(p.id),
            skin_url: p.skin_url,
            cape_url: p.cape_url,
            owns_minecraft: entitlements.owns_minecraft || entitlements.can_play_minecraft,
        },
        None => MsaAuthResult {
            username: "Microsoft Account".to_string(),
            uuid: None,
            skin_url: None,
            cape_url: None,
            owns_minecraft: false,
        },
    };

    Ok((secrets, summary))
}

/// Refreshes an existing MSA session using its stored refresh token.
pub async fn refresh_msa_session(
    client_id: &str,
    stored: &MsaSessionSecrets,
) -> Result<(MsaSessionSecrets, MsaAuthResult), MsaAuthError> {
    if stored.msa_refresh_token.is_empty() {
        return Err(MsaAuthError::Auth(
            "Stored refresh token is empty. Please sign in again.".to_string(),
        ));
    }
    let mut refreshed = refresh_msa_token(client_id, &stored.msa_refresh_token).await?;
    if refreshed.refresh_token.is_empty() {
        refreshed.refresh_token = stored.msa_refresh_token.clone();
    }
    complete_msa_login(client_id, refreshed).await
}

/// Resolves the MSA Client ID (`stored.msa_client_id` -> env -> `setting_client_id`) and
/// returns a valid session, refreshing only when expired or `force_refresh` is true.
pub async fn ensure_valid_msa_session(
    stored: &MsaSessionSecrets,
    setting_client_id: Option<&str>,
    force_refresh: bool,
) -> Result<(MsaSessionSecrets, Option<MsaAuthResult>), MsaAuthError> {
    let now = chrono::Utc::now().timestamp();
    if !force_refresh && stored.mc_expires_at > now + 60 {
        return Ok((stored.clone(), None));
    }
    let cid = if !stored.msa_client_id.trim().is_empty() {
        stored.msa_client_id.trim().to_string()
    } else {
        resolve_client_id(setting_client_id).ok_or(MsaAuthError::MissingClientId)?
    };
    let (new_secs, summary) = refresh_msa_session(&cid, stored).await?;
    Ok((new_secs, Some(summary)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_x_token_and_rejects_missing_uhs() {
        let valid = br#"{
            "Token": "xbl-tok",
            "DisplayClaims": { "xui": [{ "uhs": "userhash-123" }] }
        }"#;
        let parsed = parse_x_token_response(valid).unwrap();
        assert_eq!(parsed.token, "xbl-tok");
        assert_eq!(parsed.uhs, "userhash-123");

        let missing = br#"{ "Token": "xbl-tok", "DisplayClaims": { "xui": [{}] } }"#;
        assert!(parse_x_token_response(missing).is_err());
    }

    #[test]
    fn maps_all_known_xsts_errors() {
        let body = br#"{ "XErr": 2148916233 }"#;
        assert!(parse_xsts_error_response(body)
            .unwrap()
            .contains("Xbox Live profile"));
        assert!(map_xsts_error(2148916238).contains("underaged"));
        assert!(map_xsts_error(999).contains("999"));
    }

    #[test]
    fn parses_mc_login_entitlements_and_profile_https_upgrade() {
        let login = br#"{ "access_token": "mc-jwt", "expires_in": 86400 }"#;
        let tok = parse_mc_login_response(login).unwrap();
        assert_eq!(tok.access_token, "mc-jwt");
        assert_eq!(tok.expires_in, 86400);

        let ent = br#"{ "items": [{ "name": "product_minecraft" }, { "name": "game_minecraft" }] }"#;
        let parsed_ent = parse_entitlements_response(ent);
        assert!(parsed_ent.owns_minecraft && parsed_ent.can_play_minecraft);

        let profile = br#"{
            "id": "abcdef1234",
            "name": "Steve",
            "skins": [{ "state": "ACTIVE", "url": "http://textures.minecraft.net/texture/skin1" }],
            "capes": [{ "state": "ACTIVE", "url": "http://textures.minecraft.net/texture/cape1" }]
        }"#;
        let p = parse_mc_profile_response(profile).unwrap();
        assert_eq!(p.name, "Steve");
        assert_eq!(
            p.skin_url.as_deref(),
            Some("https://textures.minecraft.net/texture/skin1")
        );
        assert_eq!(
            p.cape_url.as_deref(),
            Some("https://textures.minecraft.net/texture/cape1")
        );
    }

    #[test]
    fn parses_device_poll_states() {
        assert!(matches!(
            parse_device_poll_body(false, br#"{"error":"authorization_pending"}"#),
            DevicePollResult::Pending
        ));
        assert!(matches!(
            parse_device_poll_body(false, br#"{"error":"slow_down"}"#),
            DevicePollResult::SlowDown
        ));
        assert!(matches!(
            parse_device_poll_body(false, br#"{"error":"expired_token"}"#),
            DevicePollResult::Expired
        ));
        assert!(matches!(
            parse_device_poll_body(
                true,
                br#"{"access_token":"a","refresh_token":"r","expires_in":3600}"#
            ),
            DevicePollResult::Authorized(_)
        ));
    }
}
