// SPDX-License-Identifier: GPL-3.0-only
//! Safe `server.properties` merger preserving comments and unknown keys.

use std::collections::BTreeMap;

/// Strips control characters (`\r`, `\n`, `\0`) to prevent property injection.
pub fn sanitize_property_value(value: &str) -> String {
    value
        .chars()
        .filter(|c| *c != '\r' && *c != '\n' && *c != '\0')
        .collect()
}

/// Merges `updates` into an existing `server.properties` file, preserving comments,
/// blank lines, key ordering, and unknown keys.
pub fn merge_server_properties(existing: &str, updates: &BTreeMap<String, String>) -> String {
    let mut remaining = updates.clone();
    let mut out = Vec::new();

    for line in existing.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            out.push(line.to_string());
            continue;
        }
        if let Some((key, _)) = line.split_once('=') {
            let key_trimmed = key.trim();
            if let Some(new_val) = remaining.remove(key_trimmed) {
                out.push(format!("{key_trimmed}={}", sanitize_property_value(&new_val)));
                continue;
            }
        }
        out.push(line.to_string());
    }

    for (key, val) in remaining {
        let clean_key = sanitize_property_value(&key);
        if !clean_key.is_empty() {
            out.push(format!("{clean_key}={}", sanitize_property_value(&val)));
        }
    }

    let mut joined = out.join("\n");
    if !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_comments_and_sanitizes_newlines() {
        let existing = "# Server config\nmotd=Old\ncustom-key=keep\n";
        let mut updates = BTreeMap::new();
        updates.insert("motd".to_string(), "Hello\nWorld\0".to_string());
        updates.insert("server-port".to_string(), "25565".to_string());

        let merged = merge_server_properties(existing, &updates);
        assert!(merged.contains("# Server config\n"));
        assert!(merged.contains("motd=HelloWorld\n"));
        assert!(merged.contains("custom-key=keep\n"));
        assert!(merged.contains("server-port=25565\n"));
    }
}
