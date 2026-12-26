// SPDX-License-Identifier: GPL-3.0-only
//! Cross-platform Bedrock Edition runtime detection and launch orchestrator
//! reusing `crate::bedrock` (Windows WinRT/GDK/UWP, macOS Wine/MetalSharp, Linux mcpelauncher).

#[cfg(windows)]
use crate::bedrock;
use crate::bedrock::WinrtScannedPackage;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const BEDROCK_RELEASE_FAMILY: &str = "Microsoft.MinecraftUWP_8wekyb3d8bbwe";
pub const BEDROCK_PREVIEW_FAMILY: &str = "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BedrockRuntimeStatus {
    pub os: String,
    pub available: bool,
    pub backend: String,
    pub detail: String,
    pub packages: Vec<WinrtScannedPackage>,
}

#[cfg(not(windows))]
fn find_in_path(binary: &str) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}

pub fn probe_bedrock_runtime() -> BedrockRuntimeStatus {
    #[cfg(windows)]
    {
        let packages = bedrock::scan_winrt_packages();
        let available = !packages.is_empty();
        let detail = if available {
            format!("Found {} installed Minecraft Bedrock package(s).", packages.len())
        } else {
            "No Microsoft.MinecraftUWP/WindowsBeta package detected. Install Bedrock from Microsoft Store or Xbox app.".to_string()
        };
        BedrockRuntimeStatus {
            os: "windows".to_string(),
            available,
            backend: "winrt-aumid".to_string(),
            detail,
            packages,
        }
    }

    #[cfg(target_os = "macos")]
    {
        let wine_path = find_in_path("wine64")
            .or_else(|| find_in_path("wine"))
            .or_else(|| {
                ["/Applications/CrossOver.app", "/Applications/Whisky.app"]
                    .iter()
                    .find(|p| Path::new(p).exists())
                    .map(|s| (*s).to_string())
            });
        let available = wine_path.is_some();
        let detail = match wine_path {
            Some(p) => format!("Detected compatibility layer: {p}"),
            None => "Install Wine/CrossOver/Whisky or mcpelauncher-mac to run Bedrock on macOS.".to_string(),
        };
        BedrockRuntimeStatus {
            os: "macos".to_string(),
            available,
            backend: "wine-metalsharp".to_string(),
            detail,
            packages: Vec::new(),
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(bin) = find_in_path("mcpelauncher-client") {
            return BedrockRuntimeStatus {
                os: "linux".to_string(),
                available: true,
                backend: "mcpelauncher-native".to_string(),
                detail: format!("Found {bin}"),
                packages: Vec::new(),
            };
        }
        let flatpak_ok = std::process::Command::new("flatpak")
            .args(["info", "io.mrarm.mcpelauncher"])
            .output()
            .is_ok_and(|o| o.status.success());
        if flatpak_ok {
            return BedrockRuntimeStatus {
                os: "linux".to_string(),
                available: true,
                backend: "mcpelauncher-flatpak".to_string(),
                detail: "Found Flatpak io.mrarm.mcpelauncher".to_string(),
                packages: Vec::new(),
            };
        }
        BedrockRuntimeStatus {
            os: "linux".to_string(),
            available: false,
            backend: "mcpelauncher".to_string(),
            detail: "Install mcpelauncher-client or Flatpak io.mrarm.mcpelauncher to launch Bedrock on Linux.".to_string(),
            packages: Vec::new(),
        }
    }
}

pub fn launch_bedrock(channel: &str, instance_dir: &Path) -> Result<String, String> {
    let is_preview = channel.eq_ignore_ascii_case("preview");

    #[cfg(windows)]
    {
        let _ = instance_dir;
        let family = if is_preview {
            BEDROCK_PREVIEW_FAMILY
        } else {
            BEDROCK_RELEASE_FAMILY
        };
        let aumid = bedrock::query_aumid_by_family(family);
        if aumid.is_empty() {
            return Err(format!(
                "Could not find installed AUMID for {family}. Install Minecraft Bedrock first."
            ));
        }
        let pid = bedrock::activate_by_aumid(&aumid, "")?;
        Ok(format!("Launched {aumid} (PID {pid})."))
    }

    #[cfg(target_os = "linux")]
    {
        let _ = is_preview;
        if let Some(bin) = find_in_path("mcpelauncher-client") {
            std::process::Command::new(bin)
                .arg("-dg")
                .arg(instance_dir)
                .spawn()
                .map_err(|e| format!("Failed to spawn mcpelauncher-client: {e}"))?;
            return Ok("Launched mcpelauncher-client.".to_string());
        }
        let flatpak_ok = std::process::Command::new("flatpak")
            .args(["info", "io.mrarm.mcpelauncher"])
            .output()
            .is_ok_and(|o| o.status.success());
        if flatpak_ok {
            std::process::Command::new("flatpak")
                .args(["run", "io.mrarm.mcpelauncher", "-dg"])
                .arg(instance_dir)
                .spawn()
                .map_err(|e| format!("Failed to launch Flatpak mcpelauncher: {e}"))?;
            return Ok("Launched Flatpak io.mrarm.mcpelauncher.".to_string());
        }
        Err("mcpelauncher is not installed on this Linux system.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (is_preview, instance_dir);
        let status = probe_bedrock_runtime();
        if !status.available {
            return Err(status.detail);
        }
        Err(format!(
            "Detected {} — automated macOS Bedrock prefix setup requires configuring your GDK/Wine bundle path.",
            status.detail
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_probe_returns_current_os() {
        let s = probe_bedrock_runtime();
        assert!(!s.os.is_empty());
        assert!(!s.backend.is_empty());
    }
}
