use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderMode {
    Sync,
    Mount,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderSetting {
    pub enabled: bool,
    pub mode: FolderMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bucket {
    pub id: String,
    /// Nome de exibição e subpasta local (sanitizado).
    pub name: String,
    pub provider: String,
    pub region: String,
    #[serde(default)]
    pub endpoint: String,
    pub bucket: String,
    #[serde(default)]
    pub folders: BTreeMap<String, FolderSetting>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub local_root: String,
    pub poll_interval_secs: u64,
    pub vfs_cache_max_size: String,
    #[serde(default)]
    pub paused: bool,
    /// Caminho do binário rclone; vazio = autodetectar.
    #[serde(default)]
    pub rclone_path: String,
    #[serde(default)]
    pub buckets: Vec<Bucket>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            local_root: "~/BucketDrive".into(),
            poll_interval_secs: 300,
            vfs_cache_max_size: "10G".into(),
            paused: false,
            rclone_path: String::new(),
            buckets: vec![],
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("bucket-drive")
}

pub fn state_dir() -> PathBuf {
    dirs::state_dir()
        .unwrap_or_else(|| dirs::config_dir().unwrap_or_else(|| PathBuf::from("~/.config")))
        .join("bucket-drive")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

pub fn baselines_file() -> PathBuf {
    state_dir().join("baselines.json")
}

pub fn expand_tilde(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(p)
}

/// Pasta local de um par bucket/pasta: <localRoot>/<bucket.name>/<folder>
pub fn local_folder(cfg: &AppConfig, bucket: &Bucket, folder: &str) -> PathBuf {
    expand_tilde(&cfg.local_root)
        .join(sanitize_name(&bucket.name))
        .join(folder)
}

pub fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            c => c,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn load() -> AppConfig {
    match fs::read_to_string(config_file()) {
        Ok(txt) => serde_json::from_str(&txt).unwrap_or_else(|e| {
            log::error!("config.json inválido ({e}); usando defaults");
            AppConfig::default()
        }),
        Err(_) => AppConfig::default(),
    }
}

pub fn save(cfg: &AppConfig) -> anyhow::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("config.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(cfg)?)?;
    fs::rename(&tmp, config_file())?;
    Ok(())
}

/// Baselines do bisync já estabelecidos (chave "<bucketId>/<folder>").
pub fn load_baselines() -> BTreeMap<String, bool> {
    fs::read_to_string(baselines_file())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn mark_baseline(key: &str) {
    let mut b = load_baselines();
    b.insert(key.to_string(), true);
    if let Some(dir) = baselines_file().parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(baselines_file(), serde_json::to_string_pretty(&b).unwrap_or_default());
}

pub fn dir_is_empty(p: &Path) -> bool {
    match fs::read_dir(p) {
        Ok(mut rd) => rd.next().is_none(),
        Err(_) => true, // não existe = vazio
    }
}