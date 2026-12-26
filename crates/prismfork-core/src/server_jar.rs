// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only metadata resolvers for PaperMC v2 and Fabric dedicated server jars.

use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const PAPER_PROJECT_URL: &str = "https://api.papermc.io/v2/projects/paper";

#[derive(Debug, Error)]
pub enum ServerJarError {
    #[error("Invalid Minecraft version string")]
    InvalidVersion,
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperProjectResponse {
    pub project_id: String,
    pub versions: Vec<String>,
}

/// Validates a Minecraft version segment before interpolating it into a URL path.
pub fn is_valid_mc_version_segment(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 || trimmed.contains("..") {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

pub async fn fetch_paper_versions() -> Result<Vec<String>, reqwest::Error> {
    let client = http_client()?;
    let resp: PaperProjectResponse = client
        .get(PAPER_PROJECT_URL)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(resp.versions)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperBuildsResponse {
    pub builds: Vec<u32>,
}

pub async fn fetch_paper_latest_build(mc_version: &str) -> Result<Option<u32>, ServerJarError> {
    let clean = mc_version.trim();
    if !is_valid_mc_version_segment(clean) {
        return Err(ServerJarError::InvalidVersion);
    }
    let client = http_client()?;
    let url = format!("{PAPER_PROJECT_URL}/versions/{clean}");
    let resp: PaperBuildsResponse = client.get(url).send().await?.error_for_status()?.json().await?;
    Ok(resp.builds.into_iter().max())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_mc_version_segment() {
        assert!(is_valid_mc_version_segment("1.21.4"));
        assert!(is_valid_mc_version_segment("1.21.5-rc1"));
        assert!(!is_valid_mc_version_segment(""));
        assert!(!is_valid_mc_version_segment("../admin"));
        assert!(!is_valid_mc_version_segment("1.21?foo=bar"));
        assert!(!is_valid_mc_version_segment("1.21/builds"));
    }
}
