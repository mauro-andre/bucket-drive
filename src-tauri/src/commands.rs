use crate::config::{self, AppConfig, Bucket, FolderMode, FolderSetting};
use crate::engine::{key_of, Engine, FolderStatus};
use crate::{rclone, secrets};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;

type Eng<'a> = State<'a, Arc<Engine>>;

fn errstr(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RcloneInfo {
    pub found: bool,
    pub path: String,
    pub version: String,
}

#[tauri::command]
pub async fn get_rclone_info(eng: Eng<'_>) -> Result<RcloneInfo, String> {
    let cfg = eng.cfg_snapshot();
    match rclone::find_rclone(&cfg.rclone_path) {
        Some(p) => {
            let version = rclone::version(&p).await.unwrap_or_default();
            Ok(RcloneInfo { found: true, path: p.to_string_lossy().into_owned(), version })
        }
        None => Ok(RcloneInfo { found: false, path: String::new(), version: String::new() }),
    }
}

#[tauri::command]
pub fn get_config(eng: Eng<'_>) -> AppConfig {
    eng.cfg_snapshot()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPayload {
    pub local_root: String,
    pub poll_interval_secs: u64,
    pub vfs_cache_max_size: String,
    pub rclone_path: String,
}

#[tauri::command]
pub fn save_settings(eng: Eng<'_>, payload: SettingsPayload) -> Result<(), String> {
    let root_changed = {
        let mut cfg = eng.cfg.lock().unwrap();
        let changed = cfg.local_root != payload.local_root;
        cfg.local_root = payload.local_root;
        cfg.poll_interval_secs = payload.poll_interval_secs.max(30);
        cfg.vfs_cache_max_size = payload.vfs_cache_max_size;
        cfg.rclone_path = payload.rclone_path;
        config::save(&cfg).map_err(errstr)?;
        changed
    };
    if root_changed {
        // workers antigos apontam para o root antigo: derruba todos e reconcilia
        eng.stop_all_workers();
    }
    eng.reconcile();
    Ok(())
}

#[tauri::command]
pub fn list_buckets(eng: Eng<'_>) -> Vec<Bucket> {
    eng.cfg_snapshot().buckets
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddBucketPayload {
    pub name: String,
    pub provider: String,
    pub region: String,
    pub endpoint: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    #[serde(default)]
    pub local_path: String,
}

#[tauri::command]
pub async fn add_bucket(eng: Eng<'_>, payload: AddBucketPayload) -> Result<Bucket, String> {
    if payload.name.trim().is_empty() || payload.bucket.trim().is_empty() {
        return Err("nome e bucket são obrigatórios".into());
    }
    if payload.access_key.trim().is_empty() || payload.secret_key.trim().is_empty() {
        return Err("access key e secret key são obrigatórias".into());
    }
    let cfg = eng.cfg_snapshot();
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| "rclone não encontrado — instale-o primeiro".to_string())?;

    let bucket = Bucket {
        id: uuid::Uuid::new_v4().to_string(),
        name: config::sanitize_name(payload.name.trim()),
        provider: payload.provider.trim().to_string(),
        region: payload.region.trim().to_string(),
        endpoint: payload.endpoint.trim().to_string(),
        bucket: payload.bucket.trim().to_string(),
        local_path: payload.local_path.trim().to_string(),
        folders: Default::default(),
    };
    let creds = secrets::Credentials {
        access_key: payload.access_key.trim().to_string(),
        secret_key: payload.secret_key.trim().to_string(),
    };

    // testa a conexão listando a raiz antes de salvar
    rclone::list_dirs(&rclone, &bucket, &creds, "").await.map_err(errstr)?;

    secrets::store(&bucket.id, &creds).await.map_err(errstr)?;
    {
        let mut cfg = eng.cfg.lock().unwrap();
        cfg.buckets.push(bucket.clone());
        config::save(&cfg).map_err(errstr)?;
    }
    Ok(bucket)
}

#[tauri::command]
pub fn set_bucket_local_path(eng: Eng<'_>, bucket_id: String, local_path: String) -> Result<(), String> {
    {
        let mut cfg = eng.cfg.lock().unwrap();
        let bucket = cfg
            .buckets
            .iter_mut()
            .find(|b| b.id == bucket_id)
            .ok_or_else(|| "bucket não encontrado".to_string())?;
        bucket.local_path = local_path.trim().to_string();
        config::save(&cfg).map_err(errstr)?;
    }
    // raiz mudou: derruba workers do bucket e invalida baselines
    // (o próximo sync re-estabelece o baseline na nova raiz)
    eng.stop_bucket_workers(&bucket_id);
    config::clear_baselines(&bucket_id);
    eng.reconcile();
    Ok(())
}

#[tauri::command]
pub async fn remove_bucket(eng: Eng<'_>, bucket_id: String) -> Result<(), String> {
    {
        let mut cfg = eng.cfg.lock().unwrap();
        cfg.buckets.retain(|b| b.id != bucket_id);
        config::save(&cfg).map_err(errstr)?;
    }
    eng.reconcile();
    let _ = secrets::delete(&bucket_id).await;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub name: String,
    pub enabled: bool,
    pub mode: FolderMode,
    pub remote_exists: bool,
    pub local_exists: bool,
    pub status: Option<FolderStatus>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListFoldersResponse {
    pub folders: Vec<FolderInfo>,
    pub root_files: Vec<String>,
}

#[tauri::command]
pub async fn list_folders(eng: Eng<'_>, bucket_id: String) -> Result<ListFoldersResponse, String> {
    let cfg = eng.cfg_snapshot();
    let bucket = cfg
        .buckets
        .iter()
        .find(|b| b.id == bucket_id)
        .cloned()
        .ok_or_else(|| "bucket não encontrado".to_string())?;
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| "rclone não encontrado".to_string())?;
    let creds = secrets::load(&bucket.id).await.map_err(errstr)?;

    let remote_dirs = rclone::list_dirs(&rclone, &bucket, &creds, "").await.map_err(errstr)?;
    let root_files = rclone::list_files(&rclone, &bucket, &creds, "").await.map_err(errstr)?;
    let statuses = eng.statuses_snapshot();

    // diretórios locais da raiz do bucket: pastas criadas localmente também
    // aparecem no navegador (prontas para serem marcadas)
    let local_dirs: Vec<String> = std::fs::read_dir(config::bucket_root(&cfg, &bucket))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();

    let mut names: Vec<String> = remote_dirs.clone();
    for f in bucket.folders.keys().chain(local_dirs.iter()) {
        if f != config::ROOT && !names.contains(f) {
            names.push(f.clone());
        }
    }
    names.sort();

    let mut folders: Vec<FolderInfo> = names
        .into_iter()
        .map(|name| {
            let setting = bucket.folders.get(&name);
            let key = key_of(&bucket.id, &name);
            FolderInfo {
                enabled: setting.map(|s| s.enabled).unwrap_or(false),
                mode: setting.map(|s| s.mode).unwrap_or(FolderMode::Sync),
                remote_exists: remote_dirs.contains(&name),
                local_exists: local_dirs.contains(&name),
                name,
                status: statuses.iter().find(|s| s.key == key).cloned(),
            }
        })
        .collect();

    // entrada especial: raiz do bucket (cobre tudo, inclusive arquivos soltos)
    let root_setting = bucket.folders.get(config::ROOT);
    let root_key = key_of(&bucket.id, config::ROOT);
    folders.insert(
        0,
        FolderInfo {
            name: config::ROOT.to_string(),
            enabled: root_setting.map(|s| s.enabled).unwrap_or(false),
            // default mount: evita baixar o bucket inteiro sem querer
            mode: root_setting.map(|s| s.mode).unwrap_or(FolderMode::Mount),
            remote_exists: true,
            local_exists: config::bucket_root(&cfg, &bucket).is_dir(),
            status: statuses.iter().find(|s| s.key == root_key).cloned(),
        },
    );

    Ok(ListFoldersResponse { folders, root_files })
}

#[tauri::command]
pub fn set_folder(eng: Eng<'_>, bucket_id: String, folder: String, enabled: bool, mode: FolderMode) -> Result<(), String> {
    {
        let mut cfg = eng.cfg.lock().unwrap();
        let bucket = cfg
            .buckets
            .iter_mut()
            .find(|b| b.id == bucket_id)
            .ok_or_else(|| "bucket não encontrado".to_string())?;
        let root_enabled = bucket.folders.get(config::ROOT).map(|s| s.enabled).unwrap_or(false);
        if folder == config::ROOT && enabled {
            // raiz cobre tudo: desativa pastas individuais (preserva as prefs)
            for (f, s) in bucket.folders.iter_mut() {
                if f != config::ROOT {
                    s.enabled = false;
                }
            }
        } else if folder != config::ROOT && enabled && root_enabled {
            return Err("a raiz do bucket está ativa e já cobre esta pasta — desmarque a raiz primeiro".into());
        }
        bucket.folders.insert(folder, FolderSetting { enabled, mode });
        config::save(&cfg).map_err(errstr)?;
    }
    eng.reconcile();
    Ok(())
}

#[tauri::command]
pub fn sync_now(eng: Eng<'_>, bucket_id: String, folder: String) -> Result<(), String> {
    eng.sync_now(&key_of(&bucket_id, &folder)).map_err(errstr)
}

#[tauri::command]
pub fn get_statuses(eng: Eng<'_>) -> Vec<FolderStatus> {
    eng.statuses_snapshot()
}

#[tauri::command]
pub fn toggle_pause(eng: Eng<'_>) -> bool {
    eng.toggle_pause()
}

#[tauri::command]
pub fn open_local(eng: Eng<'_>, bucket_id: Option<String>) -> Result<(), String> {
    let cfg = eng.cfg_snapshot();
    let path = match bucket_id {
        Some(id) => {
            let bucket = cfg
                .buckets
                .iter()
                .find(|b| b.id == id)
                .ok_or_else(|| "bucket não encontrado".to_string())?;
            config::bucket_root(&cfg, bucket)
        }
        None => config::expand_tilde(&cfg.local_root),
    };
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    std::process::Command::new("xdg-open")
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}