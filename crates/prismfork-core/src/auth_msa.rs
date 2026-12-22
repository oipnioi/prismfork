// SPDX-License-Identifier: GPL-3.0-only
//! Microsoft OAuth device-code helper (HTTPS-only, zero hardcoded client IDs or secrets).

use crate::meta::http_client;
use serde::{Deserialize, Serialize};

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MSA_SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCodeResponse {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
}

/// Reads the Microsoft OAuth Client ID from `PRISMFORK_MSA_CLIENT_ID`.
pub fn client_id_from_env() -> Option<String> {
    std::env::var("PRISMFORK_MSA_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub async fn request_device_code(client_id: &str) -> Result<DeviceCodeResponse, reqwest::Error> {
    let client = http_client()?;
    client
        .post(DEVICE_CODE_URL)
        .form(&[("client_id", client_id), ("scope", MSA_SCOPE)])
        .send()
        .await?
        .error_for_status()?
        .json::<DeviceCodeResponse>()
        .await
}
