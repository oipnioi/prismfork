// SPDX-License-Identifier: GPL-3.0-only
//! PrismFork core library (pure Rust, zero C/C++/Qt/CMake dependencies).

pub mod archive_path;
pub mod auth_msa;
pub mod bedrock;
pub mod bedrock_pe;
pub mod bedrock_runtime;
pub mod coop;
pub mod curseforge;
pub mod db;
pub mod instance_ops;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod logs;
pub mod mc_runtime;
pub mod meta;
pub mod mod_bisect;
pub mod modpacks;
pub mod modrinth;
pub mod murmur2;
pub mod news;
pub mod play_hub;
pub mod secrets;
pub mod server_jar;
pub mod server_ping;
pub mod server_props;
pub mod servers;
pub mod skins;
pub mod string_utils;
pub mod thirdparty_packs;
pub mod updater;
pub mod version;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInfo {
    pub name: String,
    pub edition: String,
    pub version: String,
    pub os: String,
    pub arch: String,
}

impl LauncherInfo {
    pub fn current() -> Self {
        Self {
            name: "PrismFork".to_string(),
            edition: "Unified Edition".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
        }
    }
}
