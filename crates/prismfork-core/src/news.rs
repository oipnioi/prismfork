// SPDX-License-Identifier: GPL-3.0-only
//! HTTPS-only launcher release notes & news fetcher (GitHub Releases API).

use crate::meta::http_client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const RELEASES_FEED_URL: &str = "https://api.github.com/repos/oipnioi/prismfork/releases?per_page=8";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NewsEntry {
    pub tag: String,
    pub title: String,
    pub published_at: String,
    pub summary: String,
    pub url: String,
}

pub fn parse_news_entries(bytes: &[u8]) -> Vec<NewsEntry> {
    let Ok(arr) = serde_json::from_slice::<Vec<Value>>(bytes) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter(|obj| !obj.get("draft").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|obj| {
            let tag = obj.get("tag_name")?.as_str()?.trim().to_string();
            let title = obj
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&tag)
                .to_string();
            let published_at = obj
                .get("published_at")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(10)
                .collect();
            let summary = obj
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .lines()
                .take(4)
                .collect::<Vec<_>>()
                .join("\n");
            let url = obj
                .get("html_url")
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("https://"))
                .unwrap_or("")
                .to_string();
            Some(NewsEntry {
                tag,
                title,
                published_at,
                summary,
                url,
            })
        })
        .collect()
}

pub async fn fetch_releases_news() -> Result<Vec<NewsEntry>, reqwest::Error> {
    let client = http_client()?;
    let bytes = client
        .get(RELEASES_FEED_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_news_entries(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_news_entries_and_skips_drafts() {
        let raw = br#"[
            {"tag_name":"v1.0.2","name":"PrismFork 1.0.2","published_at":"2026-12-22T00:00:00Z","body":"Line1\nLine2","html_url":"https://github.com/oipnioi/prismfork/releases/tag/v1.0.2","draft":false},
            {"tag_name":"v9.9.9","draft":true}
        ]"#;
        let entries = parse_news_entries(raw);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].tag, "v1.0.2");
        assert_eq!(entries[0].published_at, "2026-12-22");
    }
}
