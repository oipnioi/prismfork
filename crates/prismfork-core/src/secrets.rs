// SPDX-License-Identifier: GPL-3.0-only
//! OS keyring storage for Microsoft/Minecraft OAuth tokens.
//!
//! Tokens are NEVER stored in SQLite, logs, or frontend state. All keyring calls
//! run on a dedicated plain OS thread to avoid blocking Tokio or nesting runtimes
//! on Linux `async-secret-service` (`zbus`).

use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;
use tokio::sync::oneshot;

const KEYRING_SERVICE: &str = "org.prismfork.desktop";

#[derive(Clone, Serialize, Deserialize)]
pub struct MsaSessionSecrets {
    pub msa_client_id: String,
    pub msa_access_token: String,
    pub msa_refresh_token: String,
    pub mc_access_token: String,
    pub mc_expires_at: i64,
}

impl fmt::Debug for MsaSessionSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsaSessionSecrets")
            .field("msa_client_id", &self.msa_client_id)
            .field("msa_access_token", &"[REDACTED]")
            .field("msa_refresh_token", &"[REDACTED]")
            .field("mc_access_token", &"[REDACTED]")
            .field("mc_expires_at", &self.mc_expires_at)
            .finish()
    }
}

#[derive(Debug, Error)]
pub enum SecretStoreError {
    #[error("OS keyring error: {0}")]
    Keyring(String),
    #[error("Secret serialization error: {0}")]
    Serialization(String),
    #[error("Secret worker thread terminated unexpectedly")]
    ThreadFailed,
}

fn keyring_key(account_id: &str) -> String {
    format!("msa:{account_id}")
}

async fn run_on_os_thread<T, F>(work: F) -> Result<T, SecretStoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, SecretStoreError> + Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.await.map_err(|_| SecretStoreError::ThreadFailed)?
}

pub async fn store_msa_secrets(
    account_id: &str,
    secrets: &MsaSessionSecrets,
) -> Result<(), SecretStoreError> {
    let key = keyring_key(account_id);
    let payload = serde_json::to_string(secrets)
        .map_err(|e| SecretStoreError::Serialization(e.to_string()))?;

    run_on_os_thread(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, &key)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))?;
        entry
            .set_password(&payload)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))
    })
    .await
}

pub async fn load_msa_secrets(
    account_id: &str,
) -> Result<Option<MsaSessionSecrets>, SecretStoreError> {
    let key = keyring_key(account_id);

    run_on_os_thread(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, &key)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(raw) => {
                let parsed = serde_json::from_str::<MsaSessionSecrets>(&raw)
                    .map_err(|e| SecretStoreError::Serialization(e.to_string()))?;
                Ok(Some(parsed))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretStoreError::Keyring(e.to_string())),
        }
    })
    .await
}

pub async fn delete_msa_secrets(account_id: &str) -> Result<(), SecretStoreError> {
    delete_named_secret(&keyring_key(account_id)).await
}

pub async fn store_named_secret(key: &str, value: &str) -> Result<(), SecretStoreError> {
    let key_owned = key.to_string();
    let val_owned = value.to_string();
    run_on_os_thread(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, &key_owned)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))?;
        entry
            .set_password(&val_owned)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))
    })
    .await
}

pub async fn load_named_secret(key: &str) -> Result<Option<String>, SecretStoreError> {
    let key_owned = key.to_string();
    run_on_os_thread(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, &key_owned)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretStoreError::Keyring(e.to_string())),
        }
    })
    .await
}

pub async fn delete_named_secret(key: &str) -> Result<(), SecretStoreError> {
    let key_owned = key.to_string();
    run_on_os_thread(move || {
        let entry = keyring::Entry::new(KEYRING_SERVICE, &key_owned)
            .map_err(|e| SecretStoreError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretStoreError::Keyring(e.to_string())),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_all_tokens() {
        let s = MsaSessionSecrets {
            msa_client_id: "client-123".to_string(),
            msa_access_token: "super-secret-msa".to_string(),
            msa_refresh_token: "super-secret-refresh".to_string(),
            mc_access_token: "super-secret-mc".to_string(),
            mc_expires_at: 123456,
        };
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("super-secret"));
        assert!(dbg.contains("[REDACTED]"));
        assert!(dbg.contains("client-123"));
    }
}
