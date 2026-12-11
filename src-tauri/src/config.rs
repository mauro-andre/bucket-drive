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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderScope {
    /// Só os arquivos diretos deste nível; subpastas invisíveis ao par.
    Folder,
    /// Pasta + tudo abaixo.
    Subtree,
}

fn default_scope() -> FolderScope {
    FolderScope::Subtree
}

/// Presença da entrada no mapa = pasta ativa.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderSetting {
    /// Campo legado (pré-escopo): migrado no load, nunca salvo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub mode: FolderMode,
    #[serde(default = "default_scope")]
    pub scope: FolderScope,
}

impl FolderSetting {
    pub fn new(mode: FolderMode, scope: FolderScope) -> Self {
        Self { enabled: None, mode, scope }
    }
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
    /// Idioma da UI; vazio = detectar do SO na primeira execução.
    #[serde(default)]
    pub language: String,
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
            language: String::new(),
            buckets: vec![],
        }
    }
}

/// Detecção do idioma do SO — usada SOMENTE na primeira execução (config sem idioma).
/// pt-BR → "pt-BR"; qualquer outro → "en".
pub fn detect_language() -> String {
    let raw = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LC_MESSAGES"))
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    let norm = raw.to_lowercase().replace('-', "_");
    if norm.starts_with("pt_br") {
        "pt-BR".to_string()
    } else {
        "en".to_string()
    }
}

/// Config e state em $HOME fixos, mesmo em sandbox (Flatpak redireciona XDG_*
/// para .var/app/<id>/): o estado do sync (baselines/locks) precisa ser único
/// entre métodos de instalação (toolbox/release/flatpak), senão baselines
/// divergentes conflitam. Credenciais já são compartilhadas via keyring.
pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("~"))
        .join(".config/bucket-drive")
}

pub fn state_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("~"))
        .join(".local/state/bucket-drive")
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

/// Normaliza raiz local vinda do seletor de pastas. Em sistemas ostree
/// (Kinoite/Silverblue) /home é symlink para /var/home, e o portal retorna
/// /home/... — que NÃO existe dentro do sandbox Flatpak. Sem isto, o
/// create_dir_all criaria um /home privado no sandbox e o sync baixaria
/// "para o nada" (invisível no host, perdido no restart).
pub fn normalize_local_path(p: &str) -> String {
    let trimmed = p.trim();
    let path = expand_tilde(trimmed);
    if path.exists() {
        return trimmed.to_string();
    }
    if let Some(rest) = path.to_string_lossy().strip_prefix("/home/") {
        let alt = PathBuf::from("/var/home").join(rest);
        if alt.exists() {
            return alt.to_string_lossy().into_owned();
        }
    }
    trimmed.to_string()
}

/// Pasta especial que representa a raiz inteira do bucket.
pub const ROOT: &str = ".";

/// Nome seguro para caminhos de estado (workdir/cache/logs).
pub fn path_name(folder: &str) -> String {
    if folder == ROOT {
        "_raiz_".to_string()
    } else {
        folder.replace('/', "_")
    }
}

/// Raiz local do bucket: pasta escolhida pelo usuário ou <localRoot>/<nome>.
pub fn bucket_root(cfg: &AppConfig, bucket: &Bucket) -> PathBuf {
    if bucket.local_path.trim().is_empty() {
        expand_tilde(&cfg.local_root).join(sanitize_name(&bucket.name))
    } else {
        expand_tilde(&normalize_local_path(bucket.local_path.trim()))
    }
}

/// Pasta local de um par bucket/pasta: <raiz do bucket>/<relpath>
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

// ---------- Regras de cobertura (árvore) ----------

/// Pai de um relpath: "." → None; "a" → Some(""); "a/b" → Some("a").
pub fn parent_path(p: &str) -> Option<&str> {
    if p == ROOT {
        return None;
    }
    match p.rfind('/') {
        Some(i) => Some(&p[..i]),
        None => Some(""),
    }
}

/// `anc` é ancestral estrito de `desc`? (raiz é ancestral de todos)
pub fn is_ancestor(anc: &str, desc: &str) -> bool {
    if anc == desc {
        return false;
    }
    if anc == ROOT {
        return true;
    }
    desc.starts_with(&format!("{anc}/"))
}

/// Ancestral ativo mais próximo que cobre `path`:
/// scope=subtree (cobre descendentes) ou mode=mount (FUSE: nada ativo dentro).
pub fn covered_by(folders: &BTreeMap<String, FolderSetting>, path: &str) -> Option<String> {
    let mut best: Option<String> = None;
    for (k, s) in folders {
        if is_ancestor(k, path) && (s.scope == FolderScope::Subtree || s.mode == FolderMode::Mount) {
            let closer = best.as_ref().map(|b| k.len() > b.len()).unwrap_or(true);
            if closer {
                best = Some(k.clone());
            }
        }
    }
    best
}

pub fn active_descendants(folders: &BTreeMap<String, FolderSetting>, path: &str) -> Vec<String> {
    folders.keys().filter(|k| is_ancestor(path, k)).cloned().collect()
}

pub fn has_active_descendants(folders: &BTreeMap<String, FolderSetting>, path: &str) -> bool {
    folders.keys().any(|k| is_ancestor(path, k))
}

/// Há arquivos que o par enxerga? (folder = só arquivos diretos; subtree = qualquer entrada)
pub fn local_has_files(local: &Path, scope: FolderScope) -> bool {
    match fs::read_dir(local) {
        Ok(rd) => rd.flatten().any(|e| match scope {
            FolderScope::Folder => e.path().is_file(),
            FolderScope::Subtree => true,
        }),
        Err(_) => false,
    }
}

pub fn load() -> AppConfig {
    let mut cfg: AppConfig = match fs::read_to_string(config_file()) {
        Ok(txt) => serde_json::from_str(&txt).unwrap_or_else(|e| {
            log::error!("config.json inválido ({e}); usando defaults");
            AppConfig::default()
        }),
        Err(_) => AppConfig::default(),
    };
    // migração do formato legado {enabled, mode}: enabled=false → remove;
    // enabled=true/ausente → ativo com scope subtree (semântica preservada)
    for b in &mut cfg.buckets {
        b.folders.retain(|_, s| s.enabled != Some(false));
        for s in b.folders.values_mut() {
            s.enabled = None;
        }
    }
    // primeira execução: detecta idioma do SO e persiste (depois só manual)
    if cfg.language.is_empty() {
        cfg.language = detect_language();
        let _ = save(&cfg);
    }
    cfg
}

pub fn save(cfg: &AppConfig) -> anyhow::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("config.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(cfg)?)?;
    fs::rename(&tmp, config_file())?;
    Ok(())
}

/// Baselines do bisync já estabelecidos (chave "<bucketId>/<relpath>").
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

/// Invalida o baseline de um par (mudança de escopo/modo/conversão).
pub fn clear_baseline(key: &str) {
    let mut b = load_baselines();
    b.remove(key);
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