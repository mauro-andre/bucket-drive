//! Credenciais: Secret Service (KWallet/GNOME Keyring) via oo7.
//! Fallback: arquivo 0600 em ~/.config/bucket-drive/secrets.json se não há serviço.
//! Credenciais NUNCA vão para argv, logs ou config.json.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const SERVICE: &str = "bucket-drive";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub access_key: String,
    pub secret_key: String,
}

static USE_KEYRING: OnceLock<bool> = OnceLock::new();

fn attrs(bucket_id: &str) -> HashMap<String, String> {
    HashMap::from([
        ("service".to_string(), SERVICE.to_string()),
        ("bucket".to_string(), bucket_id.to_string()),
    ])
}

fn secrets_file() -> std::path::PathBuf {
    crate::config::config_dir().join("secrets.json")
}

fn file_load_all() -> HashMap<String, Credentials> {
    std::fs::read_to_string(secrets_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn file_save_all(map: &HashMap<String, Credentials>) -> anyhow::Result<()> {
    let dir = crate::config::config_dir();
    std::fs::create_dir_all(&dir)?;
    let path = secrets_file();
    std::fs::write(&path, serde_json::to_string_pretty(map)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Decide o backend uma vez no startup.
pub async fn init() {
    let ok = match oo7::Keyring::host().await {
        Ok(k) => k.unlock().await.is_ok(),
        Err(e) => {
            log::warn!("Secret Service indisponível ({e}); usando arquivo protegido 0600");
            false
        }
    };
    let _ = USE_KEYRING.set(ok);
    log::info!("backend de credenciais: {}", if ok { "keyring (Secret Service)" } else { "arquivo 0600" });
}

fn use_keyring() -> bool {
    *USE_KEYRING.get().unwrap_or(&false)
}

pub async fn store(bucket_id: &str, creds: &Credentials) -> anyhow::Result<()> {
    let json = serde_json::to_vec(creds)?;
    if use_keyring() {
        let keyring = oo7::Keyring::host().await?;
        keyring.unlock().await?;
        keyring
            .create_item(
                &format!("Bucket Drive — {bucket_id}"),
                &attrs(bucket_id),
                &json,
                true,
            )
            .await?;
    } else {
        let mut all = file_load_all();
        all.insert(bucket_id.to_string(), creds.clone());
        file_save_all(&all)?;
    }
    Ok(())
}

pub async fn load(bucket_id: &str) -> anyhow::Result<Credentials> {
    if use_keyring() {
        let keyring = oo7::Keyring::host().await?;
        keyring.unlock().await?;
        let items = keyring.search_items(&attrs(bucket_id)).await?;
        let item = items
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("credenciais não encontradas no keyring"))?;
        let secret = item.secret().await?;
        let creds: Credentials = serde_json::from_slice(secret.as_bytes())?;
        Ok(creds)
    } else {
        file_load_all()
            .remove(bucket_id)
            .ok_or_else(|| anyhow::anyhow!("credenciais não encontradas"))
    }
}

pub async fn delete(bucket_id: &str) -> anyhow::Result<()> {
    if use_keyring() {
        let keyring = oo7::Keyring::host().await?;
        keyring.unlock().await?;
        keyring.delete(&attrs(bucket_id)).await?;
    } else {
        let mut all = file_load_all();
        all.remove(bucket_id);
        file_save_all(&all)?;
    }
    Ok(())
}