// SPDX-License-Identifier: GPL-3.0-only
//! Minecraft Java skin upload and cape selection helpers (HTTPS-only, zero extra crates).

use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use thiserror::Error;

const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const MC_SKINS_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MC_ACTIVE_CAPE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_SKIN_BYTES: usize = 1024 * 1024;

#[derive(Debug, Error)]
pub enum SkinError {
    #[error("Invalid skin file: {0}")]
    InvalidFile(String),
    #[error("Invalid skin variant (expected 'classic' or 'slim')")]
    InvalidVariant,
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapeEntry {
    pub id: String,
    pub state: String,
    pub url: String,
    pub alias: String,
}

pub fn validate_png_skin_bytes(bytes: &[u8]) -> Result<(), SkinError> {
    if bytes.len() < PNG_MAGIC.len() || bytes.len() > MAX_SKIN_BYTES {
        return Err(SkinError::InvalidFile(
            "Skin must be a PNG smaller than 1 MB.".to_string(),
        ));
    }
    if &bytes[..8] != PNG_MAGIC {
        return Err(SkinError::InvalidFile("File is not a valid PNG.".to_string()));
    }
    Ok(())
}

/// Builds an RFC 7578 `multipart/form-data` payload for uploading a Minecraft skin.
pub fn build_skin_multipart_body(boundary: &str, variant: &str, png_bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(png_bytes.len() + 256);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(png_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

pub async fn fetch_capes(mc_access_token: &str) -> Result<Vec<CapeEntry>, SkinError> {
    let client = http_client().map_err(|e| SkinError::Http(e.to_string()))?;
    let bytes = client
        .get(MC_PROFILE_URL)
        .bearer_auth(mc_access_token)
        .send()
        .await
        .map_err(|e| SkinError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| SkinError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| SkinError::Http(e.to_string()))?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| SkinError::Parse(e.to_string()))?;
    let Some(arr) = doc.get("capes").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(arr
        .iter()
        .filter_map(|c| {
            let id = c.get("id")?.as_str()?.to_string();
            let state = c.get("state").and_then(Value::as_str).unwrap_or("").to_string();
            let raw_url = c.get("url").and_then(Value::as_str).unwrap_or("");
            let url = raw_url.replace("http://textures.minecraft.net", "https://textures.minecraft.net");
            let alias = c.get("alias").and_then(Value::as_str).unwrap_or("").to_string();
            Some(CapeEntry {
                id,
                state,
                url,
                alias,
            })
        })
        .collect())
}

pub async fn set_active_cape(mc_access_token: &str, cape_id: &str) -> Result<(), SkinError> {
    let client = http_client().map_err(|e| SkinError::Http(e.to_string()))?;
    let trimmed = cape_id.trim();
    let req = if trimmed.is_empty() {
        client.delete(MC_ACTIVE_CAPE_URL).bearer_auth(mc_access_token)
    } else {
        client
            .put(MC_ACTIVE_CAPE_URL)
            .bearer_auth(mc_access_token)
            .json(&json!({ "capeId": trimmed }))
    };
    req.send()
        .await
        .map_err(|e| SkinError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| SkinError::Http(e.to_string()))?;
    Ok(())
}

pub async fn upload_skin_file(
    mc_access_token: &str,
    png_path: &Path,
    variant: &str,
) -> Result<Option<String>, SkinError> {
    let var_norm = variant.trim().to_ascii_lowercase();
    if var_norm != "classic" && var_norm != "slim" {
        return Err(SkinError::InvalidVariant);
    }
    let png_bytes = std::fs::read(png_path).map_err(|e| SkinError::InvalidFile(e.to_string()))?;
    validate_png_skin_bytes(&png_bytes)?;

    let boundary = format!("PrismForkSkin{}", uuid::Uuid::new_v4().simple());
    let body = build_skin_multipart_body(&boundary, &var_norm, &png_bytes);
    let client = http_client().map_err(|e| SkinError::Http(e.to_string()))?;
    let resp_bytes = client
        .post(MC_SKINS_URL)
        .bearer_auth(mc_access_token)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| SkinError::Http(e.to_string()))?
        .error_for_status()
        .map_err(|e| SkinError::Http(e.to_string()))?
        .bytes()
        .await
        .map_err(|e| SkinError::Http(e.to_string()))?;

    let profile = crate::auth_msa::parse_mc_profile_response(&resp_bytes)
        .map_err(|e| SkinError::Parse(e.to_string()))?;
    Ok(profile.skin_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_png_magic_and_builds_multipart() {
        assert!(validate_png_skin_bytes(b"not a png").is_err());
        let mut fake_png = PNG_MAGIC.to_vec();
        fake_png.extend_from_slice(&[0u8; 16]);
        assert!(validate_png_skin_bytes(&fake_png).is_ok());

        let body = build_skin_multipart_body("BOUND", "slim", &fake_png);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("--BOUND\r\n"));
        assert!(text.contains("name=\"variant\"\r\n\r\nslim\r\n"));
        assert!(text.contains("Content-Type: image/png"));
        assert!(text.ends_with("--BOUND--\r\n"));
    }
}
