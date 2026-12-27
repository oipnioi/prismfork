// SPDX-License-Identifier: GPL-3.0-only
//! Async Java instance launch builder with Quick Play args, kill control, and log anonymization.

use crate::logs::anonymize_log;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtraLaunchOptions {
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub extra_jvm_args: Vec<String>,
}

pub fn apply_extra_launch_options(
    jvm_args: &mut Vec<String>,
    game_args: &mut Vec<String>,
    opts: &ExtraLaunchOptions,
) {
    for raw in &opts.extra_jvm_args {
        for token in raw.split_whitespace() {
            if !token.is_empty() && !token.contains('\0') {
                jvm_args.push(token.to_string());
            }
        }
    }

    if let Some(width) = opts.window_width
        && width > 0
        && !game_args.iter().any(|arg| arg == "--width")
    {
        game_args.push("--width".to_string());
        game_args.push(width.to_string());
    }

    if let Some(height) = opts.window_height
        && height > 0
        && !game_args.iter().any(|arg| arg == "--height")
    {
        game_args.push("--height".to_string());
        game_args.push(height.to_string());
    }
}

/// Spawns a Java process, drains stdout and stderr concurrently, and listens on
/// `kill_rx` so callers can terminate the running game without leaving orphans.
pub async fn spawn_java_managed<F>(
    java_path: &Path,
    working_dir: &Path,
    jvm_args: &[String],
    main_class: &str,
    game_args: &[String],
    mut kill_rx: oneshot::Receiver<()>,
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

    #[cfg(windows)]
    {
        // Hide the extra console window for GUI launches on Windows.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn()?;
    let (tx, mut rx) = mpsc::channel::<String>(512);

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
    let mut kill_closed = false;
    let status = loop {
        tokio::select! {
            maybe_line = rx.recv() => {
                match maybe_line {
                    Some(line) => on_log_line(line),
                    None => break child.wait().await?,
                }
            }
            kill_res = &mut kill_rx, if !kill_closed => {
                if kill_res.is_ok() {
                    let _ = child.kill().await;
                    break child.wait().await?;
                }
                kill_closed = true;
            }
        }
    };

    if let Some(t) = stdout_task {
        let _ = t.await;
    }
    if let Some(t) = stderr_task {
        let _ = t.await;
    }
    while let Ok(line) = rx.try_recv() {
        on_log_line(line);
    }

    Ok(status.code())
}

/// Convenience wrapper without an external kill signal.
pub async fn spawn_java_with_logs<F>(
    java_path: &Path,
    working_dir: &Path,
    jvm_args: &[String],
    main_class: &str,
    game_args: &[String],
    on_log_line: F,
) -> Result<Option<i32>, std::io::Error>
where
    F: FnMut(String) + Send,
{
    let (_tx, rx) = oneshot::channel();
    spawn_java_managed(java_path, working_dir, jvm_args, main_class, game_args, rx, on_log_line).await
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

    #[test]
    fn applies_extra_launch_options_safely() {
        let mut jvm = vec!["-Xmx2G".to_string()];
        let mut game = vec!["--username".to_string(), "Steve".to_string()];
        let opts = ExtraLaunchOptions {
            window_width: Some(1280),
            window_height: Some(720),
            extra_jvm_args: vec![
                "-XX:+UseG1GC   -Dsome.prop=1".to_string(),
                "".to_string(),
                "-Dbad\0arg".to_string(),
            ],
        };
        apply_extra_launch_options(&mut jvm, &mut game, &opts);
        assert_eq!(jvm, vec!["-Xmx2G", "-XX:+UseG1GC", "-Dsome.prop=1"]);
        assert_eq!(
            game,
            vec!["--username", "Steve", "--width", "1280", "--height", "720"]
        );

        // Calling again must not duplicate --width/--height.
        let mut game_dup = vec!["--width".to_string(), "800".to_string()];
        let opts_dup = ExtraLaunchOptions {
            window_width: Some(1920),
            window_height: Some(0),
            extra_jvm_args: Vec::new(),
        };
        apply_extra_launch_options(&mut Vec::new(), &mut game_dup, &opts_dup);
        assert_eq!(game_dup, vec!["--width", "800"]);
    }
}
