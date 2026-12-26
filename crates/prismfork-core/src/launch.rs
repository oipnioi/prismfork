// SPDX-License-Identifier: GPL-3.0-only
//! Async Java instance launch builder with Quick Play args and log anonymization.

use crate::logs::anonymize_log;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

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

/// Spawns a Java process and drains both stdout and stderr concurrently so a noisy
/// JVM writing to stderr can never fill the OS pipe buffer and hang the game.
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
    let (tx, mut rx) = mpsc::channel::<String>(256);

    let stdout_task = child.stdout.take().map(|stdout| {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(anonymize_log(&line)).await.is_err() {
                    break;
                }
            }
        })
    });

    let stderr_task = child.stderr.take().map(|stderr| {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(anonymize_log(&line)).await.is_err() {
                    break;
                }
            }
        })
    });

    drop(tx);
    while let Some(line) = rx.recv().await {
        on_log_line(line);
    }

    if let Some(t) = stdout_task {
        let _ = t.await;
    }
    if let Some(t) = stderr_task {
        let _ = t.await;
    }

    let status = child.wait().await?;
    Ok(status.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_quick_play_args() {
        assert_eq!(
            build_quick_play_args(&QuickPlayTarget::Singleplayer("MyWorld".to_string())),
            vec!["--quickPlaySingleplayer", "MyWorld"]
        );
        assert_eq!(
            build_quick_play_args(&QuickPlayTarget::Multiplayer("127.0.0.1:25565".to_string())),
            vec!["--quickPlayMultiplayer", "127.0.0.1:25565"]
        );
    }
}
