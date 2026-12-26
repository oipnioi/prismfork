use serde::Serialize;
use serde_json::Value;


#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ParsedReleaseInfo {
    pub tag: String,
    pub name: String,
    pub notes: String,
    pub html_url: String,
    pub is_newer: bool,
}

fn parse_ver_parts(raw: &str) -> (Vec<u32>, Option<&str>) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = clean.split('+').next().unwrap_or("");
    let (main_part, pre) = match without_build.split_once('-') {
        Some((m, p)) => (m, if p.is_empty() { None } else { Some(p) }),
        None => (without_build, None),
    };
    let nums = main_part.split('.').filter_map(|p| p.parse::<u32>().ok()).collect();
    (nums, pre)
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

pub fn is_version_newer(latest_tag: &str, current_version: &str) -> bool {
    let (a, pre_a) = parse_ver_parts(latest_tag);
    let (b, pre_b) = parse_ver_parts(current_version);
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        if va != vb {
            return va > vb;
        }
    }
    compare_prerelease(pre_a, pre_b) == std::cmp::Ordering::Greater
}

pub fn parse_github_release(json: &[u8], current_version: &str) -> Option<ParsedReleaseInfo> {
    let doc: Value = serde_json::from_slice(json).ok()?;
    let release_obj = if let Some(obj) = doc.as_object() {
        obj.clone()
    } else {
        doc.as_array()?
            .iter()
            .filter_map(|v| v.as_object())
            .find(|obj| !obj.get("draft").and_then(|v| v.as_bool()).unwrap_or(false))?
            .clone()
    };

    let tag = release_obj.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let raw_name = release_obj.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    let name = if raw_name.is_empty() { tag.clone() } else { raw_name.to_string() };
    let notes = release_obj.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let html_url = release_obj.get("html_url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let is_newer = is_version_newer(&tag, current_version);

    Some(ParsedReleaseInfo {
        tag,
        name,
        notes,
        html_url,
        is_newer,
    })
}

pub async fn check_github_update(current_version: &str) -> Result<Option<ParsedReleaseInfo>, reqwest::Error> {
    let client = crate::meta::http_client()?;
    let bytes = client
        .get("https://api.github.com/repos/oipnioi/prismfork/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    Ok(parse_github_release(&bytes, current_version))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_compare_and_release_parse() {
        assert!(is_version_newer("v1.0.1", "1.0.0"));
        assert!(!is_version_newer("v1.0.0", "1.0.0"));
        assert!(is_version_newer("1.0.2", "1.0.2-beta"));
        assert!(!is_version_newer("1.0.2-beta", "1.0.2"));
        assert!(is_version_newer("1.0.2-beta.2", "1.0.2-beta.1"));
        assert!(!is_version_newer("1.0.2-beta.1", "1.0.2-beta.2"));
        assert!(!is_version_newer("1.0.2-beta+build.1", "1.0.2-beta"));
        let json = br#"{"tag_name":"v1.2.0","name":"PrismFork 1.2.0","body":"Notes","html_url":"https://github.com/oipnioi/prismfork/releases/tag/v1.2.0"}"#;
        let info = parse_github_release(json, "1.0.0").unwrap();
        assert!(info.is_newer);
        assert_eq!(info.tag, "v1.2.0");
    }
}
