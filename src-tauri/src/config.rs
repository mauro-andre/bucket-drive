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
    /// Raiz local escolhida pelo usuário; vazio = <localRoot>/<name>.
    #[serde(default)]
    pub local_path: String,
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

/// Raiz local do bucket: pasta escolhida pelo usuário ou <localRoot>/<nome>.
pub fn bucket_root(cfg: &AppConfig, bucket: &Bucket) -> PathBuf {
    if bucket.local_path.trim().is_empty() {
        expand_tilde(&cfg.local_root).join(sanitize_name(&bucket.name))
    } else {
        expand_tilde(bucket.local_path.trim())
    }
}

/// Pasta especial que representa a raiz inteira do bucket.
pub const ROOT: &str = ".";

/// Nome seguro para usar em caminhos de estado (workdir/cache/logs).
pub fn path_name(folder: &str) -> &str {
    if folder == ROOT {
        "_raiz_"
    } else {
        folder
    }
}

/// Pasta local de um par bucket/pasta: <raiz do bucket>/<folder>
pub fn local_folder(cfg: &AppConfig, bucket: &Bucket, folder: &str) -> PathBuf {
    if folder == ROOT {
        bucket_root(cfg, bucket)
    } else {
        bucket_root(cfg, bucket).join(folder)
    }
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
    save_baselines(&b);
}

/// Invalida os baselines de um bucket (ex.: raiz local mudou).
pub fn clear_baselines(bucket_id: &str) {
    let mut b = load_baselines();
    b.retain(|k, _| !k.starts_with(&format!("{bucket_id}/")));
    save_baselines(&b);
}

fn save_baselines(b: &BTreeMap<String, bool>) {
    if let Some(dir) = baselines_file().parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(baselines_file(), serde_json::to_string_pretty(b).unwrap_or_default());
}

pub fn dir_is_empty(p: &Path) -> bool {
    match fs::read_dir(p) {
        Ok(mut rd) => rd.next().is_none(),
        Err(_) => true, // não existe = vazio
    }
}