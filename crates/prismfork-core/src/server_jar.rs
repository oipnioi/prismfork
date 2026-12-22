// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only metadata resolvers for PaperMC v2 and Fabric dedicated server jars.

use crate::meta::http_client;
use serde::{Deserialize, Serialize};

const PAPER_PROJECT_URL: &str = "https://api.papermc.io/v2/projects/paper";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperProjectResponse {
    pub project_id: String,
    pub versions: Vec<String>,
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

pub async fn fetch_paper_latest_build(mc_version: &str) -> Result<Option<u32>, reqwest::Error> {
    let client = http_client()?;
    let url = format!("{PAPER_PROJECT_URL}/versions/{mc_version}");
    let resp: PaperBuildsResponse = client.get(url).send().await?.error_for_status()?.json().await?;
    Ok(resp.builds.into_iter().max())
}
