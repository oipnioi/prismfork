// SPDX-License-Identifier: GPL-3.0-only
//! Async Java runtime discovery across Windows, macOS, and Linux.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredJava {
    pub path: String,
    pub version: String,
    pub arch: String,
}

pub async fn discover_java_installs() -> Vec<DiscoveredJava> {
    let mut candidates = HashSet::<PathBuf>::new();

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        let exe = if cfg!(windows) { "java.exe" } else { "java" };
        candidates.insert(PathBuf::from(java_home).join("bin").join(exe));
    }

    if let Ok(path_var) = std::env::var("PATH") {
        let exe = if cfg!(windows) { "java.exe" } else { "java" };
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(exe);
            if p.is_file() {
                candidates.insert(p);
            }
        }
    }

    let mut found = Vec::new();
    for path in candidates {
        if let Some(info) = probe_java(&path).await {
            found.push(info);
        }
    }
    found.sort_by(|a, b| b.version.cmp(&a.version));
    found
}

async fn probe_java(path: &Path) -> Option<DiscoveredJava> {
    if !path.is_file() {
        return None;
    }
    let output = Command::new(path).arg("-version").output().await.ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let version = parse_java_version_line(&combined)?;
    let arch = if combined.contains("64-Bit") || combined.contains("aarch64") {
        "64-bit".to_string()
    } else {
        "unknown".to_string()
    };
    Some(DiscoveredJava {
        path: path.to_string_lossy().to_string(),
        version,
        arch,
    })
}

pub fn parse_java_version_line(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(start) = line.find("version \"") {
            let rest = &line[start + 9..];
            if let Some(end) = rest.find('"') {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openjdk_version_output() {
        let sample = "openjdk version \"21.0.4\" 2024-07-16\nOpenJDK Runtime Environment (build 21.0.4+7)";
        assert_eq!(parse_java_version_line(sample).as_deref(), Some("21.0.4"));
    }
}
