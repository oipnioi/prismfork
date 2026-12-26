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

fn java_exe_name() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

fn collect_standard_java_dirs(candidates: &mut HashSet<PathBuf>) {
    let exe = java_exe_name();

    #[cfg(windows)]
    {
        let roots = [
            std::env::var_os("ProgramFiles").map(PathBuf::from),
            std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
            std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs")),
        ];
        let vendors = [
            "Eclipse Adoptium",
            "Zulu",
            "Microsoft",
            "Java",
            "Temurin",
            "BellSoft",
            "Amazon Corretto",
        ];
        for root in roots.into_iter().flatten() {
            for vendor in vendors {
                let vendor_dir = root.join(vendor);
                if let Ok(entries) = std::fs::read_dir(vendor_dir) {
                    for entry in entries.flatten() {
                        let candidate = entry.path().join("bin").join(exe);
                        if candidate.is_file() {
                            candidates.insert(candidate);
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let jvm_root = Path::new("/Library/Java/JavaVirtualMachines");
        if let Ok(entries) = std::fs::read_dir(jvm_root) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("Contents/Home/bin").join(exe);
                if candidate.is_file() {
                    candidates.insert(candidate);
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let jvm_roots = ["/usr/lib/jvm", "/usr/java"];
        for root in jvm_roots {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let candidate = entry.path().join("bin").join(exe);
                    if candidate.is_file() {
                        candidates.insert(candidate);
                    }
                }
            }
        }
    }
}

fn collect_managed_java_dir(root: &Path, depth: usize, candidates: &mut HashSet<PathBuf>) {
    if depth == 0 {
        return;
    }
    let exe = java_exe_name();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.file_name().and_then(|n| n.to_str()) == Some(exe)
                && p.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()) == Some("bin")
            {
                candidates.insert(p);
            } else if p.is_dir() {
                collect_managed_java_dir(&p, depth - 1, candidates);
            }
        }
    }
}

pub async fn discover_java_installs_with_root(managed_root: Option<&Path>) -> Vec<DiscoveredJava> {
    let mut candidates = HashSet::<PathBuf>::new();
    let exe = java_exe_name();

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.insert(PathBuf::from(java_home).join("bin").join(exe));
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(exe);
            if p.is_file() {
                candidates.insert(p);
            }
        }
    }

    collect_standard_java_dirs(&mut candidates);
    if let Some(root) = managed_root {
        collect_managed_java_dir(root, 6, &mut candidates);
    }

    let mut found = Vec::new();
    let mut seen_canon = HashSet::<PathBuf>::new();
    for path in candidates {
        let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_canon.insert(canon) {
            continue;
        }
        if let Some(info) = probe_java(&path).await {
            found.push(info);
        }
    }
    found.sort_by(|a, b| crate::version::compare_versions(&b.version, &a.version));
    found
}

pub async fn discover_java_installs() -> Vec<DiscoveredJava> {
    discover_java_installs_with_root(None).await
}

pub async fn probe_java(path: &Path) -> Option<DiscoveredJava> {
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
