// SPDX-License-Identifier: GPL-3.0-only
//! Async Java instance launch builder with Quick Play args and log anonymization.

use crate::logs::anonymize_log;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuickPlayTarget {
    Singleplayer(String),
    Multiplayer(String),
}

pub fn build_quick_play_args(target: &QuickPlayTarget) -> Vec<String> {
    match target {
        QuickPlayTarget::Singleplayer(world) => {
            vec!["--quickPlaySingleplayer".to_string(), world.clone()]
        }
        QuickPlayTarget::Multiplayer(addr) => {
            vec!["--quickPlayMultiplayer".to_string(), addr.clone()]
        }
    }
}

pub async fn spawn_java_with_logs<F>(
    java_path: &Path,
    working_dir: &Path,
    jvm_args: &[String],
    main_class: &str,
    game_args: &[String],
    mut on_log_line: F,
) -> Result<Option<i32>, std::io::Error>
where
    F: FnMut(String) + Send,
{
    let mut cmd = Command::new(java_path);
    cmd.current_dir(working_dir)
        .args(jvm_args)
        .arg(main_class)
        .args(game_args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd.spawn()?;
    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            on_log_line(anonymize_log(&line));
        }
    }
    let status = child.wait().await?;
    Ok(status.code())
}
