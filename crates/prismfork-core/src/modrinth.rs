// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only Modrinth v2 search client (zero telemetry, zero ads).

use crate::meta::http_client;
use serde::{Deserialize, Serialize};

const MODRINTH_SEARCH_URL: &str = "https://api.modrinth.com/v2/search";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthSearchResponse {
    pub hits: Vec<ModrinthProjectHit>,
    pub total_hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModrinthProjectHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub project_type: String,
    pub downloads: u64,
}

pub async fn search_projects(
    query: &str,
    project_type: Option<&str>,
    limit: u32,
) -> Result<Vec<ModrinthProjectHit>, reqwest::Error> {
    let client = http_client()?;
    let limit = limit.clamp(1, 50).to_string();
    let mut req = client
        .get(MODRINTH_SEARCH_URL)
        .query(&[("query", query), ("limit", limit.as_str())]);

    if let Some(pt) = project_type.filter(|s| !s.is_empty()) {
        let facets = format!("[[\"project_type:{pt}\"]]");
        req = req.query(&[("facets", facets)]);
    }

    let resp: ModrinthSearchResponse = req.send().await?.error_for_status()?.json().await?;
    Ok(resp.hits)
}
