// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only search clients for ATLauncher, FTB, and Technic modpack catalogs.

use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ATL_PACKS_URL: &str = "https://api.atlauncher.com/v1/packs/simple";
const FTB_SEARCH_URL: &str = "https://api.feed-the-beast.com/v1/modpacks/public/modpack/search/20";
const TECHNIC_SEARCH_URL: &str = "https://api.technicpack.net/search";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPackHit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: String,
    pub url: Option<String>,
}

pub fn parse_atlauncher_packs(bytes: &[u8], query: &str) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(data) = doc.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let q = query.trim().to_ascii_lowercase();
    data.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let desc = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if !q.is_empty()
                && !name.to_ascii_lowercase().contains(&q)
                && !desc.to_ascii_lowercase().contains(&q)
            {
                return None;
            }
            let id = item
                .get("id")
                .and_then(Value::as_u64)
                .map(|n| n.to_string())
                .unwrap_or_else(|| name.clone());
            Some(ExternalPackHit {
                id,
                name,
                description: desc,
                source: "atlauncher".to_string(),
                url: None,
            })
        })
        .take(30)
        .collect()
}

pub async fn search_atlauncher(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(ATL_PACKS_URL)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_atlauncher_packs(&bytes, query))
}

pub fn parse_ftb_search(bytes: &[u8]) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(packs) = doc.get("packs").and_then(Value::as_array) else {
        return Vec::new();
    };
    packs
        .iter()
        .filter_map(|id_val| id_val.as_u64())
        .take(20)
        .map(|id| ExternalPackHit {
            id: id.to_string(),
            name: format!("FTB Pack #{id}"),
            description: format!("Feed The Beast public pack ID {id}"),
            source: "ftb".to_string(),
            url: Some(format!("https://www.feed-the-beast.com/modpacks/{id}")),
        })
        .collect()
}

pub async fn search_ftb(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(FTB_SEARCH_URL)
        .query(&[("term", query.trim())])
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_ftb_search(&bytes))
}

pub fn parse_technic_search(bytes: &[u8]) -> Vec<ExternalPackHit> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let Some(packs) = doc.get("modpacks").and_then(Value::as_array) else {
        return Vec::new();
    };
    packs
        .iter()
        .filter_map(|item| {
            let slug = item.get("slug")?.as_str()?.to_string();
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&slug)
                .to_string();
            let url = item
                .get("url")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("https://"))
                .map(ToString::to_string);
            Some(ExternalPackHit {
                id: slug.clone(),
                name,
                description: format!("Technic slug: {slug}"),
                source: "technic".to_string(),
                url,
            })
        })
        .take(25)
        .collect()
}

pub async fn search_technic(query: &str) -> Result<Vec<ExternalPackHit>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(TECHNIC_SEARCH_URL)
        .query(&[("q", query.trim()), ("build", "prismfork")])
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_technic_search(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_atlauncher_ftb_and_technic_catalogs() {
        let atl = br#"{"data":[{"id":1,"name":"SkyFactory","description":"Skyblock pack"},{"id":2,"name":"Other","description":"Tech"}]}"#;
        let atl_hits = parse_atlauncher_packs(atl, "sky");
        assert_eq!(atl_hits.len(), 1);
        assert_eq!(atl_hits[0].name, "SkyFactory");

        let ftb = br#"{"packs":[123,456]}"#;
        assert_eq!(parse_ftb_search(ftb).len(), 2);

        let tech = br#"{"modpacks":[{"slug":"tekkit","name":"Tekkit","url":"https://www.technicpack.net/modpack/tekkit"}]}"#;
        let tech_hits = parse_technic_search(tech);
        assert_eq!(tech_hits.len(), 1);
        assert_eq!(tech_hits[0].id, "tekkit");
    }
}
