use crate::config::{self, AppConfig, Bucket, FolderMode, FolderScope, FolderSetting};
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
pub fn probe(msg: String) {
    log::error!("PROBE: {msg}");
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
    pub language: String,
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
        if payload.language == "en" || payload.language == "pt-BR" {
            cfg.language = payload.language;
        }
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
        return Err(crate::i18n::tr(&eng.lang(), "errRequiredFields", &[]));
    }
    if payload.access_key.trim().is_empty() || payload.secret_key.trim().is_empty() {
        return Err(crate::i18n::tr(&eng.lang(), "errRequiredKeys", &[]));
    }
    let cfg = eng.cfg_snapshot();
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errRcloneNotFound", &[]))?;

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
pub async fn set_bucket_local_path(eng: Eng<'_>, bucket_id: String, local_path: String) -> Result<(), String> {
    {
        let mut cfg = eng.cfg.lock().unwrap();
        let bucket = cfg
            .buckets
            .iter_mut()
            .find(|b| b.id == bucket_id)
            .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
        bucket.local_path = local_path.trim().to_string();
        config::save(&cfg).map_err(errstr)?;
    }
    // raiz mudou: derruba workers do bucket (espera sair) e invalida baselines
    // (o próximo sync re-estabelece o baseline na nova raiz)
    eng.stop_bucket_workers_async(&bucket_id).await;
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
pub struct TreeNode {
    pub name: String,
    pub relpath: String,
    pub remote_exists: bool,
    pub local_exists: bool,
    pub setting: Option<FolderSetting>,
    pub status: Option<FolderStatus>,
    pub covered_by: Option<String>,
    pub covered_reason: Option<String>,
    pub has_active_descendants: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListFoldersResponse {
    pub nodes: Vec<TreeNode>,
    pub files_count: usize,
}

fn node_for(
    bucket: &Bucket,
    name: String,
    relpath: String,
    remote_exists: bool,
    local_exists: bool,
    statuses: &[FolderStatus],
    lang: &str,
) -> TreeNode {
    let covered = config::covered_by(&bucket.folders, &relpath);
    let reason = covered.as_ref().map(|anc| {
        let s = bucket.folders.get(anc).unwrap();
        if s.mode == FolderMode::Mount {
            crate::i18n::tr(lang, "coveredMount", &[("anc", anc)])
        } else {
            crate::i18n::tr(lang, "coveredSubtree", &[("anc", anc)])
        }
    });
    let key = key_of(&bucket.id, &relpath);
    let setting = bucket.folders.get(&relpath).cloned();
    let status = statuses.iter().find(|s| s.key == key).cloned();
    let has_desc = config::has_active_descendants(&bucket.folders, &relpath);
    TreeNode {
        name,
        relpath,
        remote_exists,
        local_exists,
        setting,
        status,
        covered_by: covered,
        covered_reason: reason,
        has_active_descendants: has_desc,
    }
}

#[tauri::command]
pub async fn list_folders(eng: Eng<'_>, bucket_id: String, subpath: Option<String>) -> Result<ListFoldersResponse, String> {
    let sub = subpath.unwrap_or_default();
    if sub.split('/').any(|p| p == ".." || p == ".") {
        return Err(crate::i18n::tr(&eng.lang(), "errInvalidPath", &[]));
    }
    let cfg = eng.cfg_snapshot();
    let bucket = cfg
        .buckets
        .iter()
        .find(|b| b.id == bucket_id)
        .cloned()
        .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errRcloneNotFound", &[]))?;
    let creds = secrets::load(&bucket.id).await.map_err(errstr)?;

    let remote_dirs = rclone::list_dirs(&rclone, &bucket, &creds, &sub).await.map_err(errstr)?;
    let files_count = rclone::list_files(&rclone, &bucket, &creds, &sub).await.map_err(errstr)?.len();
    let statuses = eng.statuses_snapshot();

    let local_base = if sub.is_empty() {
        config::bucket_root(&cfg, &bucket)
    } else {
        config::bucket_root(&cfg, &bucket).join(&sub)
    };
    let local_dirs: Vec<String> = std::fs::read_dir(&local_base)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();

    // união: remoto ∪ local ∪ config neste nível
    let mut names: Vec<String> = remote_dirs.clone();
    for f in bucket.folders.keys() {
        if config::parent_path(f) == Some(sub.as_str()) && !names.contains(f) {
            names.push(f.rsplit('/').next().unwrap_or(f).to_string());
        }
    }
    for d in &local_dirs {
        if !names.contains(d) {
            names.push(d.clone());
        }
    }
    names.sort();
    names.dedup();

    let mut nodes: Vec<TreeNode> = names
        .into_iter()
        .map(|name| {
            let relpath = if sub.is_empty() { name.clone() } else { format!("{sub}/{name}") };
            let re = remote_dirs.iter().any(|d| *d == name);
            let le = local_dirs.iter().any(|d| *d == name);
            node_for(&bucket, name, relpath, re, le, &statuses, &cfg.language)
        })
        .collect();

    // raiz = nó comum, primeiro da lista no nível 0
    if sub.is_empty() {
        let root_key = key_of(&bucket.id, config::ROOT);
        nodes.insert(
            0,
            TreeNode {
                name: "(raiz)".into(),
                relpath: config::ROOT.into(),
                remote_exists: true,
                local_exists: config::bucket_root(&cfg, &bucket).is_dir(),
                setting: bucket.folders.get(config::ROOT).cloned(),
                status: statuses.iter().find(|s| s.key == root_key).cloned(),
                covered_by: None,
                covered_reason: None,
                has_active_descendants: bucket.folders.keys().any(|k| k != config::ROOT),
            },
        );
    }

    Ok(ListFoldersResponse { nodes, files_count })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetFolderResult {
    pub deactivated: Vec<String>,
}

fn parse_option(option: &str, lang: &str) -> Result<Option<FolderSetting>, String> {
    match option {
        "off" => Ok(None),
        "sync-folder" => Ok(Some(FolderSetting::new(FolderMode::Sync, FolderScope::Folder))),
        "sync-subtree" => Ok(Some(FolderSetting::new(FolderMode::Sync, FolderScope::Subtree))),
        "mount-folder" => Ok(Some(FolderSetting::new(FolderMode::Mount, FolderScope::Folder))),
        "mount-subtree" => Ok(Some(FolderSetting::new(FolderMode::Mount, FolderScope::Subtree))),
        _ => Err(crate::i18n::tr(lang, "errInvalidOption", &[])),
    }
}

struct Applied {
    changed: bool,
    wipe_local: bool,
    deactivated: Vec<String>,
}

/// Aplica a opção a um nó com todas as validações (R1–R5, C1).
/// Muta o bucket; o salvamento da config fica por conta do chamador.
fn apply_one(cfg: &AppConfig, bucket: &mut Bucket, relpath: &str, new: &Option<FolderSetting>) -> Result<Applied, String> {
    let old = bucket.folders.get(relpath).cloned();
    if let Some(ns) = new {
        if let Some(anc) = config::covered_by(&bucket.folders, relpath) {
            return Err(crate::i18n::tr(&cfg.language, "errCovered", &[("path", relpath), ("anc", &anc)]));
        }
        if ns.mode == FolderMode::Mount && config::has_active_descendants(&bucket.folders, relpath) {
            return Err(crate::i18n::tr(&cfg.language, "errMountNoDesc", &[]));
        }
        // C1: sync → mount exige pasta local vazia
        if old.as_ref().map(|o| o.mode == FolderMode::Sync).unwrap_or(false) && ns.mode == FolderMode::Mount {
            let local = config::local_folder(cfg, bucket, relpath);
            if !config::dir_is_empty(&local) {
                return Err(crate::i18n::tr(
                    &cfg.language,
                    "errMountNotEmpty",
                    &[("path", &local.display().to_string())],
                ));
            }
        }
    }
    // R3: subtree desativa descendentes ativos
    let mut deactivated = Vec::new();
    if let Some(ns) = new {
        if ns.scope == FolderScope::Subtree {
            for d in config::active_descendants(&bucket.folders, relpath) {
                bucket.folders.remove(&d);
                deactivated.push(d);
            }
        }
    }
    let changed = match (&old, new) {
        (Some(o), Some(n)) => o.mode != n.mode || o.scope != n.scope,
        _ => false,
    };
    let wipe_local = old.as_ref().map(|o| o.mode == FolderMode::Mount).unwrap_or(false)
        && new.as_ref().map(|n| n.mode == FolderMode::Sync).unwrap_or(false);
    match new {
        Some(ns) => {
            bucket.folders.insert(relpath.to_string(), ns.clone());
        }
        None => {
            bucket.folders.remove(relpath);
        }
    }
    Ok(Applied { changed, wipe_local, deactivated })
}

async fn post_apply(eng: &Engine, cfg: &AppConfig, bucket_id: &str, relpath: &str, applied: &Applied, turned_off: bool) {
    let key = key_of(bucket_id, relpath);
    // restart seguro: espera o worker antigo sair ANTES de subir o novo
    if applied.changed || applied.wipe_local {
        eng.stop_worker(&key).await;
    }
    if applied.wipe_local {
        if let Some(bucket) = cfg.buckets.iter().find(|b| b.id == bucket_id) {
            let local = config::local_folder(cfg, bucket, relpath);
            if local.exists() {
                let _ = std::fs::remove_dir_all(&local);
            }
            let _ = std::fs::create_dir_all(&local);
        }
    }
    if applied.changed || applied.wipe_local || turned_off {
        config::clear_baseline(&key);
    }
}

/// option: off | sync-folder | sync-subtree | mount-folder | mount-subtree
#[tauri::command]
pub async fn set_folder(eng: Eng<'_>, bucket_id: String, relpath: String, option: String) -> Result<SetFolderResult, String> {
    let new = parse_option(&option, &eng.lang())?;
    if relpath.split('/').any(|p| p == "..") {
        return Err(crate::i18n::tr(&eng.lang(), "errInvalidPath", &[]));
    }
    let turned_off = new.is_none();
    let snapshot = eng.cfg_snapshot();
    let applied = {
        let mut cfg = eng.cfg.lock().unwrap();
        let bucket = cfg
            .buckets
            .iter_mut()
            .find(|b| b.id == bucket_id)
            .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
        let a = apply_one(&snapshot, bucket, &relpath, &new)?;
        config::save(&cfg).map_err(errstr)?;
        a
    };
    post_apply(&eng, &snapshot, &bucket_id, &relpath, &applied, turned_off).await;
    eng.reconcile();
    Ok(SetFolderResult { deactivated: applied.deactivated })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSize {
    pub relpath: String,
    pub bytes: u64,
    pub count: u64,
}

/// Cache de tamanhos (bucketId/relpath → bytes, count, quando). TTL 5 min.
static SIZE_CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, (u64, u64, std::time::Instant)>>> =
    std::sync::Mutex::new(None);

/// Tamanhos das pastas de um nível (e da raiz "." = bucket inteiro quando subpath="").
/// Carrega em paralelo; a UI renderiza a árvore antes e preenche os tamanhos depois.
#[tauri::command]
pub async fn folder_sizes(eng: Eng<'_>, bucket_id: String, subpath: Option<String>) -> Result<Vec<FolderSize>, String> {
    let sub = subpath.unwrap_or_default();
    let cfg = eng.cfg_snapshot();
    let bucket = cfg
        .buckets
        .iter()
        .find(|b| b.id == bucket_id)
        .cloned()
        .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errRcloneNotFound", &[]))?;
    let creds = secrets::load(&bucket.id).await.map_err(errstr)?;

    let remote_dirs = rclone::list_dirs(&rclone, &bucket, &creds, &sub).await.map_err(errstr)?;
    let mut targets: Vec<String> = remote_dirs
        .iter()
        .map(|d| if sub.is_empty() { d.clone() } else { format!("{sub}/{d}") })
        .collect();
    for f in bucket.folders.keys() {
        if config::parent_path(f) == Some(sub.as_str()) && !targets.contains(f) {
            targets.push(f.clone());
        }
    }
    if sub.is_empty() && !targets.contains(&config::ROOT.to_string()) {
        targets.push(config::ROOT.to_string());
    }

    let mut results = Vec::new();
    let mut pending = Vec::new();
    {
        let mut guard = SIZE_CACHE.lock().unwrap();
        let map = guard.get_or_insert_with(std::collections::HashMap::new);
        for t in &targets {
            let ck = format!("{bucket_id}/{t}");
            match map.get(&ck) {
                Some((b, c, when)) if when.elapsed() < std::time::Duration::from_secs(300) => {
                    results.push(FolderSize { relpath: t.clone(), bytes: *b, count: *c });
                }
                _ => pending.push(t.clone()),
            }
        }
    }

    let mut set = tokio::task::JoinSet::new();
    for t in pending {
        let (rc, b, cr) = (rclone.clone(), bucket.clone(), creds.clone());
        let ck = format!("{bucket_id}/{t}");
        set.spawn(async move {
            match rclone::size(&rc, &b, &cr, &t).await {
                Ok((bytes, count)) => {
                    let mut guard = SIZE_CACHE.lock().unwrap();
                    guard
                        .get_or_insert_with(std::collections::HashMap::new)
                        .insert(ck, (bytes, count, std::time::Instant::now()));
                    Some(FolderSize { relpath: t, bytes, count })
                }
                Err(e) => {
                    log::warn!("size {t}: {e:#}");
                    None
                }
            }
        });
    }
    while let Some(r) = set.join_next().await {
        if let Ok(Some(fs)) = r {
            results.push(fs);
        }
    }
    Ok(results)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkProblem {
    pub relpath: String,
    pub message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkResult {
    pub applied: Vec<String>,
    pub deactivated: Vec<String>,
    pub problems: Vec<BulkProblem>,
}

/// Aplicação em lote: processa rasos-primeiro (pais antes de filhos) para que
/// as regras de cobertura decidam conflitos de forma determinística.
#[tauri::command]
pub async fn set_folders_bulk(eng: Eng<'_>, bucket_id: String, relpaths: Vec<String>, option: String) -> Result<BulkResult, String> {
    let new = parse_option(&option, &eng.lang())?;
    if relpaths.iter().any(|p| p.split('/').any(|x| x == "..")) {
        return Err(crate::i18n::tr(&eng.lang(), "errInvalidPath", &[]));
    }
    let turned_off = new.is_none();
    let snapshot = eng.cfg_snapshot();

    let mut paths = relpaths;
    paths.sort_by_key(|p| (p.matches('/').count(), p.clone()));
    paths.dedup();

    // opção que cobre descendentes: filho selecionado junto do pai é redundante
    let covers = new.as_ref().map(|n| n.scope == FolderScope::Subtree).unwrap_or(false);

    let mut applied_list = Vec::new();
    let mut deactivated_all = Vec::new();
    let mut problems = Vec::new();
    let mut post: Vec<(String, Applied)> = Vec::new();
    {
        let mut cfg = eng.cfg.lock().unwrap();
        let bucket = cfg
            .buckets
            .iter_mut()
            .find(|b| b.id == bucket_id)
            .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
        for p in &paths {
            if covers && paths.iter().any(|other| other != p && config::is_ancestor(other, p)) {
                problems.push(BulkProblem {
                    relpath: p.clone(),
                    message: crate::i18n::tr(&snapshot.language, "bulkCoveredBySel", &[]),
                });
                continue;
            }
            match apply_one(&snapshot, bucket, p, &new) {
                Ok(a) => {
                    applied_list.push(p.clone());
                    deactivated_all.extend(a.deactivated.iter().cloned());
                    post.push((p.clone(), a));
                }
                Err(e) => problems.push(BulkProblem { relpath: p.clone(), message: e }),
            }
        }
        config::save(&cfg).map_err(errstr)?;
    }
    for (p, a) in &post {
        post_apply(&eng, &snapshot, &bucket_id, p, a, turned_off).await;
    }
    eng.reconcile();
    Ok(BulkResult { applied: applied_list, deactivated: deactivated_all, problems })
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
                .ok_or_else(|| crate::i18n::tr(&eng.lang(), "errBucketNotFound", &[]))?;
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