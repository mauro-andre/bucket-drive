//! Orquestrador: a config é a fonte da verdade; o engine reconcilia processos
//! rclone (um worker por pasta: bisync one-shot para sync, mount longo para mount).
//!
//! - Watcher inotify (notify) com debounce de 4s dispara bisync quasi-tempo real.
//! - Poll global (intervalo configurável) dispara bisync para puxar mudanças remotas.
//! - Supressão de feedback: eventos do watcher durante/Logo após um bisync são ignorados.
//! - Pause afeta apenas os bisync; mounts permanecem montados.

use crate::config::{self, AppConfig, Bucket, FolderMode, FolderScope};
use crate::{rclone, secrets, tray};
use anyhow::Result;
use notify::Watcher;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, watch};

pub fn key_of(bucket_id: &str, folder: &str) -> String {
    format!("{bucket_id}/{folder}")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatus {
    pub key: String,
    pub bucket_id: String,
    pub folder: String,
    pub mode: FolderMode,
    /// disabled | idle | syncing | mounted | starting | error | paused
    pub state: String,
    pub last_sync: Option<String>,
    pub last_error: Option<String>,
    pub detail: Option<String>,
}

struct Worker {
    mode: FolderMode,
    scope: FolderScope,
    stop: watch::Sender<bool>,
    trigger: Option<mpsc::Sender<()>>,
}

/// Ciclo de sync agregado (poll/resume): todas as pastas sync participam;
/// no máximo UMA notificação resumida ao final, e só se houve mudanças/conflitos.
struct Cycle {
    pending: HashSet<String>,
    changed: usize,
    conflicts: usize,
}

pub struct Engine {
    app: AppHandle,
    pub cfg: Arc<Mutex<AppConfig>>,
    statuses: Arc<Mutex<HashMap<String, FolderStatus>>>,
    workers: Arc<Mutex<HashMap<String, Worker>>>,
    paused: Arc<AtomicBool>,
    busy: Arc<Mutex<HashSet<String>>>,
    cooldown: Arc<Mutex<HashMap<String, Instant>>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    watch_roots: Arc<Mutex<Vec<(PathBuf, String, FolderScope)>>>,
    global_stop: watch::Sender<bool>,
    cycle: Mutex<Option<Cycle>>,
}

impl Engine {
    pub fn new(app: AppHandle, cfg: AppConfig) -> Arc<Self> {
        let paused = Arc::new(AtomicBool::new(cfg.paused));
        let (global_stop, _) = watch::channel(false);
        Arc::new(Self {
            app,
            cfg: Arc::new(Mutex::new(cfg)),
            statuses: Arc::new(Mutex::new(HashMap::new())),
            workers: Arc::new(Mutex::new(HashMap::new())),
            paused,
            busy: Arc::new(Mutex::new(HashSet::new())),
            cooldown: Arc::new(Mutex::new(HashMap::new())),
            watcher: Mutex::new(None),
            watch_roots: Arc::new(Mutex::new(Vec::new())),
            global_stop,
            cycle: Mutex::new(None),
        })
    }

    pub fn cfg_snapshot(&self) -> AppConfig {
        self.cfg.lock().unwrap().clone()
    }

    pub fn lang(&self) -> String {
        self.cfg.lock().unwrap().language.clone()
    }

    pub fn statuses_snapshot(&self) -> Vec<FolderStatus> {
        self.statuses.lock().unwrap().values().cloned().collect()
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    fn notify(&self, title: &str, body: &str) {
        use tauri_plugin_notification::NotificationExt;
        let _ = self.app.notification().builder().title(title).body(body).show();
    }

    /// Notifica erro só se mudou (evita spam a cada watcher/poll com o mesmo erro).
    fn notify_error(&self, key: &str, title: &str, body: &str) {
        let prev = self.statuses.lock().unwrap().get(key).and_then(|s| s.last_error.clone());
        if prev.as_deref() != Some(body) {
            self.notify(title, body);
        }
    }

    fn set_status(&self, key: &str, bucket: &Bucket, folder: &str, mode: FolderMode, state: &str, detail: Option<String>, error: Option<String>) {
        let mut map = self.statuses.lock().unwrap();
        let entry = map.entry(key.to_string()).or_insert(FolderStatus {
            key: key.to_string(),
            bucket_id: bucket.id.clone(),
            folder: folder.to_string(),
            mode,
            state: state.to_string(),
            last_sync: None,
            last_error: None,
            detail: None,
        });
        entry.mode = mode;
        entry.state = state.to_string();
        entry.detail = detail;
        if error.is_some() {
            entry.last_error = error;
        }
        if state == "idle" || state == "mounted" {
            entry.last_error = None;
        }
        if state == "idle" {
            entry.last_sync = Some(chrono::Local::now().to_rfc3339());
        }
        drop(map);
        self.emit_statuses();
    }

    fn emit_statuses(&self) {
        let _ = self.app.emit("statuses", self.statuses_snapshot());
        tray::update(&self.app, &self.statuses_snapshot(), self.is_paused(), &self.lang());
    }

    pub fn start(self: &Arc<Self>) {
        log::info!("engine.start(): iniciando poll/watcher/reconcile");
        // poll global
        let eng = Arc::clone(self);
        let mut stop = self.global_stop.subscribe();
        tauri::async_runtime::spawn(async move {
            loop {
                let interval = eng.cfg_snapshot().poll_interval_secs.max(30);
                let sleep = tokio::time::sleep(Duration::from_secs(interval));
                tokio::select! {
                    _ = stop.changed() => { if *stop.borrow() { break; } }
                    _ = sleep => {}
                }
                if *stop.borrow() { break; }
                if !eng.is_paused() {
                    eng.start_cycle();
                }
            }
        });

        self.start_watcher();
        self.reconcile();
    }

    pub fn stop_all_workers(&self) {
        let workers = self.workers.lock().unwrap();
        for w in workers.values() {
            let _ = w.stop.send(true);
        }
    }

    pub fn stop_bucket_workers(&self, bucket_id: &str) {
        let prefix = format!("{bucket_id}/");
        let workers = self.workers.lock().unwrap();
        for (key, w) in workers.iter() {
            if key.starts_with(&prefix) {
                let _ = w.stop.send(true);
            }
        }
    }

    /// Para um worker e espera ele sair (mount desmonta limpo, com flush).
    pub async fn stop_worker(&self, key: &str) {
        {
            let workers = self.workers.lock().unwrap();
            if let Some(w) = workers.get(key) {
                let _ = w.stop.send(true);
            }
        }
        for _ in 0..60 {
            if !self.workers.lock().unwrap().contains_key(key) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    pub async fn stop_bucket_workers_async(&self, bucket_id: &str) {
        self.stop_bucket_workers(bucket_id);
        let prefix = format!("{bucket_id}/");
        for _ in 0..60 {
            if !self.workers.lock().unwrap().keys().any(|k| k.starts_with(&prefix)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    pub fn trigger_all_sync(&self) {
        let workers = self.workers.lock().unwrap();
        for w in workers.values() {
            if let Some(t) = &w.trigger {
                let _ = t.try_send(());
            }
        }
    }

    /// Inicia um ciclo agregado: dispara todas as pastas sync e agrega os
    /// resultados numa notificação única no final (se houver mudanças).
    pub fn start_cycle(&self) {
        let keys: HashSet<String> = self
            .workers
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, w)| w.trigger.is_some())
            .map(|(k, _)| k.clone())
            .collect();
        if !keys.is_empty() {
            *self.cycle.lock().unwrap() = Some(Cycle { pending: keys, changed: 0, conflicts: 0 });
        }
        self.trigger_all_sync();
    }

    fn cycle_report(&self, key: &str, changed: bool, conflicts: bool) {
        let mut guard = self.cycle.lock().unwrap();
        let Some(c) = guard.as_mut() else { return };
        if !c.pending.remove(key) {
            return;
        }
        if changed {
            c.changed += 1;
        }
        if conflicts {
            c.conflicts += 1;
        }
        if c.pending.is_empty() {
            let (changed, conflicts) = (c.changed, c.conflicts);
            *guard = None;
            drop(guard);
            if changed > 0 || conflicts > 0 {
                let lang = self.lang();
                let mut msg = crate::i18n::tr(&lang, "notifCycleBody", &[("n", &changed.to_string())]);
                if conflicts > 0 {
                    msg.push_str(&crate::i18n::tr(&lang, "notifCycleConflicts", &[("n", &conflicts.to_string())]));
                }
                self.notify(&crate::i18n::tr(&lang, "notifCycleTitle", &[]), &msg);
            }
        }
    }

    fn cycle_drop(&self, keys: impl Iterator<Item = String>) {
        let mut guard = self.cycle.lock().unwrap();
        if let Some(c) = guard.as_mut() {
            for k in keys {
                c.pending.remove(&k);
            }
            if c.pending.is_empty() {
                *guard = None;
            }
        }
    }

    pub fn sync_now(&self, key: &str) -> Result<()> {
        let workers = self.workers.lock().unwrap();
        let w = workers.get(key).ok_or_else(|| anyhow::anyhow!("pasta não está ativa em modo sync"))?;
        let t = w.trigger.as_ref().ok_or_else(|| anyhow::anyhow!("pasta não está em modo sync"))?;
        t.try_send(()).map_err(|_| anyhow::anyhow!("sync já enfileirado"))?;
        Ok(())
    }

    pub fn toggle_pause(&self) -> bool {
        let new = !self.paused.load(Ordering::Relaxed);
        self.paused.store(new, Ordering::Relaxed);
        {
            let mut cfg = self.cfg.lock().unwrap();
            cfg.paused = new;
            let _ = config::save(&cfg);
        }
        if !new {
            self.start_cycle();
        }
        // atualiza estados exibidos
        let snapshot: Vec<(String, Bucket, String, FolderMode)> = {
            let cfg = self.cfg_snapshot();
            let workers = self.workers.lock().unwrap();
            cfg.buckets
                .iter()
                .flat_map(|b| {
                    b.folders.iter().map(move |(f, s)| {
                        (key_of(&b.id, f), b.clone(), f.clone(), s.mode)
                    })
                })
                .filter(|(k, _, _, m)| *m == FolderMode::Sync && workers.contains_key(k))
                .collect()
        };
        for (key, bucket, folder, mode) in snapshot {
            let cur = self.statuses.lock().unwrap().get(&key).map(|s| s.state.clone());
            let state = match cur.as_deref() {
                Some("syncing") | Some("error") => continue, // não interrompe exibição de sync/erro
                _ => if new { "paused" } else { "idle" },
            };
            self.set_status(&key, &bucket, &folder, mode, state, None, None);
        }
        self.emit_statuses();
        new
    }

    /// Reconcilia processos com a config: start/stop/restart por pasta.
    pub fn reconcile(self: &Arc<Self>) {
        let cfg = self.cfg_snapshot();
        log::info!("reconcile: {} buckets, desired entries sendo computadas", cfg.buckets.len());
        let mut desired: HashMap<String, (Bucket, String, FolderMode, FolderScope)> = HashMap::new();
        for b in &cfg.buckets {
            for (f, s) in &b.folders {
                // defense in depth: nó coberto por ancestral não sobe worker
                if config::covered_by(&b.folders, f).is_some() {
                    log::warn!("config: '{f}' coberto por ancestral; ignorando no reconcile");
                    continue;
                }
                desired.insert(key_of(&b.id, f), (b.clone(), f.clone(), s.mode, s.scope));
            }
        }

        {
            let workers = self.workers.lock().unwrap();
            let mut dropped = Vec::new();
            for (key, w) in workers.iter() {
                let keep = desired
                    .get(key)
                    .map(|(_, _, m, sc)| *m == w.mode && *sc == w.scope)
                    .unwrap_or(false);
                if !keep {
                    let _ = w.stop.send(true);
                    dropped.push(key.clone());
                }
            }
            self.cycle_drop(dropped.into_iter());
        }

        for (key, (bucket, folder, mode, scope)) in &desired {
            let need_start = {
                let workers = self.workers.lock().unwrap();
                match workers.get(key) {
                    Some(w) => w.mode != *mode || w.scope != *scope,
                    None => true,
                }
            };
            if !need_start {
                continue;
            }
            let (stop_tx, stop_rx) = watch::channel(false);
            let worker = match mode {
                FolderMode::Sync => {
                    let (tx, rx) = mpsc::channel::<()>(8);
                    let eng = Arc::clone(self);
                    let (b, f, k, sc) = (bucket.clone(), folder.clone(), key.clone(), *scope);
                    let stop_clone = stop_tx.clone();
                    tauri::async_runtime::spawn(async move {
                        sync_worker(eng, b, f, k, sc, rx, stop_rx, stop_clone).await;
                    });
                    Worker { mode: *mode, scope: *scope, stop: stop_tx, trigger: Some(tx) }
                }
                FolderMode::Mount => {
                    let eng = Arc::clone(self);
                    let (b, f, k, sc) = (bucket.clone(), folder.clone(), key.clone(), *scope);
                    let stop_clone = stop_tx.clone();
                    tauri::async_runtime::spawn(async move {
                        mount_worker(eng, b, f, k, sc, stop_rx, stop_clone).await;
                    });
                    Worker { mode: *mode, scope: *scope, stop: stop_tx, trigger: None }
                }
            };
            self.workers.lock().unwrap().insert(key.clone(), worker);
        }

        // status de pastas desativadas
        {
            let mut map = self.statuses.lock().unwrap();
            map.retain(|k, _| desired.contains_key(k));
        }
        for (key, (bucket, folder, mode, _)) in &desired {
            let has = self.statuses.lock().unwrap().contains_key(key);
            if !has {
                let state = if self.is_paused() && *mode == FolderMode::Sync { "paused" } else { "idle" };
                self.set_status(key, bucket, folder, *mode, state, None, None);
            }
        }

        self.update_watches(&cfg, &desired);
        log::info!("reconcile: {} workers desejados, {} vivos", desired.len(), self.workers.lock().unwrap().len());
        self.emit_statuses();
    }

    fn update_watches(&self, cfg: &AppConfig, desired: &HashMap<String, (Bucket, String, FolderMode, FolderScope)>) {
        let roots: Vec<(PathBuf, String, FolderScope)> = desired
            .iter()
            .filter(|(_, (_, _, m, _))| *m == FolderMode::Sync)
            .map(|(k, (b, f, _, sc))| (config::local_folder(cfg, b, f), k.clone(), *sc))
            .collect();

        let mut watcher = self.watcher.lock().unwrap();
        if watcher.is_none() {
            return; // start_watcher cria quando há thread pronta
        }
        let w = watcher.as_mut().unwrap();
        let old = std::mem::replace(&mut *self.watch_roots.lock().unwrap(), roots.clone());
        for (p, _, _) in &old {
            if !roots.iter().any(|(np, _, _)| np == p) {
                let _ = w.unwatch(p);
            }
        }
        for (p, _, sc) in &roots {
            let _ = std::fs::create_dir_all(p);
            if !old.iter().any(|(op, _, _)| op == p) {
                let mode = match sc {
                    FolderScope::Subtree => notify::RecursiveMode::Recursive,
                    FolderScope::Folder => notify::RecursiveMode::NonRecursive,
                };
                let _ = w.watch(p, mode);
            }
        }
    }

    fn start_watcher(self: &Arc<Self>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(e) => {
                log::error!("inotify watcher indisponível: {e}");
                return;
            }
        };
        *self.watcher.lock().unwrap() = Some(watcher);

        let weak = Arc::downgrade(self);
        let roots = Arc::clone(&self.watch_roots);
        std::thread::spawn(move || {
            let mut last_event: HashMap<String, Instant> = HashMap::new();
            loop {
                match rx.recv_timeout(Duration::from_millis(500)) {
                    Ok(Ok(ev)) => {
                        use notify::EventKind::*;
                        if matches!(ev.kind, Access(_)) {
                            continue; // leitura de arquivo não é mudança
                        }
                        let Some(eng) = weak.upgrade() else { break };
                        let roots = roots.lock().unwrap();
                        for path in &ev.paths {
                            let hit = roots.iter().find(|(root, _, sc)| match sc {
                                FolderScope::Subtree => path.starts_with(root),
                                // "só esta pasta": apenas filhos diretos do nível
                                FolderScope::Folder => path.parent() == Some(root.as_path()),
                            });
                            if let Some((_, key, _)) = hit {
                                let busy = eng.busy.lock().unwrap().contains(key);
                                let cooling = eng
                                    .cooldown
                                    .lock()
                                    .unwrap()
                                    .get(key)
                                    .map(|t| t.elapsed() < Duration::from_secs(3))
                                    .unwrap_or(false);
                                if !busy && !cooling {
                                    last_event.insert(key.clone(), Instant::now());
                                }
                            }
                        }
                    }
                    Ok(Err(e)) => log::warn!("watcher: {e}"),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
                // debounce: 4s sem eventos novos → dispara
                let Some(eng) = weak.upgrade() else { break };
                let ready: Vec<String> = last_event
                    .iter()
                    .filter(|(_, t)| t.elapsed() >= Duration::from_secs(4))
                    .map(|(k, _)| k.clone())
                    .collect();
                for key in ready {
                    last_event.remove(&key);
                    let busy = eng.busy.lock().unwrap().contains(&key);
                    if busy || eng.is_paused() {
                        continue;
                    }
                    let workers = eng.workers.lock().unwrap();
                    if let Some(w) = workers.get(&key) {
                        if let Some(t) = &w.trigger {
                            let _ = t.try_send(());
                        }
                    }
                }
            }
        });
    }

    pub async fn shutdown(&self) {
        let _ = self.global_stop.send(true);
        {
            let workers = self.workers.lock().unwrap();
            for w in workers.values() {
                let _ = w.stop.send(true);
            }
        }
        // espera mounts desmontarem (workers se removem ao sair)
        for _ in 0..40 {
            if self.workers.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

fn remove_worker(eng: &Engine, key: &str, my_stop: &watch::Sender<bool>) {
    let mut workers = eng.workers.lock().unwrap();
    if let Some(w) = workers.get(key) {
        if w.stop.same_channel(my_stop) {
            workers.remove(key);
        }
    }
}

fn extract_lock_path(log: &str) -> Option<String> {
    let marker = "deletefile \"";
    let start = log.find(marker)? + marker.len();
    let rest = &log[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

async fn sync_worker(
    eng: Arc<Engine>,
    bucket: Bucket,
    folder: String,
    key: String,
    scope: FolderScope,
    mut trigger: mpsc::Receiver<()>,
    mut stop: watch::Receiver<bool>,
    my_stop: watch::Sender<bool>,
) {
    let mut pending = true; // catch-up inicial
    log::info!("sync_worker {key}: vivo (pending={pending})");
    loop {
        if !pending {
            tokio::select! {
                _ = stop.changed() => { if *stop.borrow() { break; } }
                r = trigger.recv() => { if r.is_none() { break; } }
            }
        }
        pending = false;
        while trigger.try_recv().is_ok() {}
        if *stop.borrow() {
            break;
        }
        if eng.is_paused() {
            eng.set_status(&key, &bucket, &folder, FolderMode::Sync, "paused", None, None);
            eng.cycle_report(&key, false, false);
            continue;
        }

        eng.busy.lock().unwrap().insert(key.clone());
        eng.set_status(&key, &bucket, &folder, FolderMode::Sync, "syncing", None, None);

        let cfg = eng.cfg_snapshot();
        let result = run_one_bisync(&cfg, &bucket, &folder, &key, scope).await;

        eng.busy.lock().unwrap().remove(&key);
        eng.cooldown.lock().unwrap().insert(key.clone(), Instant::now());

        match result {
            Ok(rep) => {
                if rep.baseline {
                    eng.notify(
                        &crate::i18n::tr(&eng.lang(), "notifBaselineTitle", &[]),
                        &crate::i18n::tr(&eng.lang(), "notifBaselineBody", &[("bucket", &bucket.name), ("folder", &folder)]),
                    );
                }
                if rep.conflicts {
                    eng.notify(
                        &crate::i18n::tr(&eng.lang(), "notifConflictTitle", &[]),
                        &crate::i18n::tr(&eng.lang(), "notifConflictBody", &[("bucket", &bucket.name), ("folder", &folder)]),
                    );
                }
                // sucesso com mudanças: só entra no resumo do ciclo (se houver);
                // fora de ciclo (watcher/manual) é silencioso — a UI mostra o status
                eng.cycle_report(&key, rep.changed, rep.conflicts);
                eng.set_status(&key, &bucket, &folder, FolderMode::Sync, "idle", Some(rep.detail), None);
            }
            Err(e) => {
                let msg = format!("{e:#}");
                log::error!("bisync {key}: {msg}");
                eng.set_status(&key, &bucket, &folder, FolderMode::Sync, "error", None, Some(msg.clone()));
                eng.notify_error(&key, &crate::i18n::tr(&eng.lang(), "notifSyncErrTitle", &[]), &format!("{}/{}: {}", bucket.name, folder, msg.chars().take(200).collect::<String>()));
            }
        }
    }
    remove_worker(&eng, &key, &my_stop);
}

struct BisyncReport {
    detail: String,
    changed: bool,
    conflicts: bool,
    baseline: bool,
}

async fn run_one_bisync(cfg: &AppConfig, bucket: &Bucket, folder: &str, key: &str, scope: FolderScope) -> Result<BisyncReport> {
    let rclone = rclone::find_rclone(&cfg.rclone_path)
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::tr(&cfg.language, "errRcloneNotFound", &[])))?;
    let creds = secrets::load(&bucket.id).await?;
    let local = config::local_folder(cfg, bucket, folder);

    let baselines = config::load_baselines();
    // pasta local sumiu com baseline estabelecido = renomeada/movida/apagada.
    // NÃO recria pasta fantasma nem roda bisync (evita safety-abort confuso):
    // erro claro e acionável.
    if baselines.contains_key(key) && !local.exists() {
        return Err(anyhow::anyhow!(
            "{}",
            crate::i18n::tr(&cfg.language, "errMissingLocal", &[("path", &local.display().to_string())])
        ));
    }
    let resync = if baselines.contains_key(key) {
        None
    } else if !config::local_has_files(&local, scope) {
        Some(rclone::ResyncMode::Path2) // remoto vence: baixa o baseline sem risco
    } else {
        Some(rclone::ResyncMode::Newer) // ambos com dados: merge pelo mais recente
    };

    let workdir = config::state_dir().join("bisync").join(&bucket.id).join(config::path_name(folder));
    let outcome = {
        let mut attempt = 0;
        loop {
            let o = rclone::run_bisync(&rclone, bucket, &creds, &local, folder, scope, resync, &workdir).await?;
            if o.success {
                break o;
            }
            // lock órfão de execução interrompida (restart/crash do app):
            // o engine é o único orquestrador deste par → remove e tenta 1x
            if attempt == 0 && o.log_tail.contains("prior lock file found") {
                if let Some(lock) = extract_lock_path(&o.log_tail) {
                    log::warn!("bisync {key}: removendo lock órfão {lock}");
                    let _ = std::fs::remove_file(&lock);
                    attempt += 1;
                    continue;
                }
            }
            return Err(anyhow::anyhow!("{}", crate::i18n::tr(&cfg.language, "errSyncFailed", &[("log", &o.log_tail)])));
        }
    };
    let baseline = resync.is_some();
    if baseline {
        config::mark_baseline(key);
    }
    let detail = if baseline {
        crate::i18n::tr(&cfg.language, "detailBaseline", &[])
    } else if outcome.conflicts {
        crate::i18n::tr(&cfg.language, "detailConflicts", &[])
    } else if outcome.changed {
        crate::i18n::tr(&cfg.language, "detailSynced", &[])
    } else {
        crate::i18n::tr(&cfg.language, "detailNoChanges", &[])
    };
    Ok(BisyncReport { detail, changed: outcome.changed, conflicts: outcome.conflicts, baseline })
}

async fn mount_worker(
    eng: Arc<Engine>,
    bucket: Bucket,
    folder: String,
    key: String,
    scope: FolderScope,
    mut stop: watch::Receiver<bool>,
    my_stop: watch::Sender<bool>,
) {
    let mut backoff = 5u64;
    loop {
        if *stop.borrow() {
            break;
        }
        let cfg = eng.cfg_snapshot();
        let local = config::local_folder(&cfg, &bucket, &folder);

        // pasta local sumiu (renomeada/movida) com raiz do bucket existente:
        // não recria pasta fantasma nem monta duplicado — erro acionável
        if !local.exists() && folder != config::ROOT && config::bucket_root(&cfg, &bucket).exists() {
            let msg = crate::i18n::tr(&cfg.language, "errMissingLocal", &[("path", &local.display().to_string())]);
            eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(msg.clone()));
            eng.notify_error(&key, &crate::i18n::tr(&eng.lang(), "notifMountErrTitle", &[]), &format!("{}/{}: {}", bucket.name, folder, msg.chars().take(200).collect::<String>()));
            break;
        }

        // sobra de mount anterior (crash/versão antiga): desmonta dos dois lados
        // (namespace do container e do host) antes de montar
        ensure_unmounted(&local).await;
        if !config::dir_is_empty(&local) {
            let msg = crate::i18n::tr(&cfg.language, "errMountNotEmpty", &[("path", &local.display().to_string())]);
            eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(msg));
            break;
        }

        let rclone = match rclone::find_rclone(&cfg.rclone_path) {
            Some(p) => p,
            None => {
                eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(crate::i18n::tr(&cfg.language, "errRcloneNotFound", &[])));
                break;
            }
        };
        let creds = match secrets::load(&bucket.id).await {
            Ok(c) => c,
            Err(e) => {
                eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(format!("{e:#}")));
                break;
            }
        };

        let safe_folder = config::path_name(&folder);
        let cache_dir = config::state_dir().join("vfs-cache").join(&bucket.id).join(&safe_folder);
        let log_file = config::state_dir().join("logs").join(format!("mount-{}-{}.log", bucket.id, safe_folder));

        eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "starting", None, None);
        let mut child = match rclone::spawn_mount(&rclone, &bucket, &creds, &local, &folder, scope, &cfg.vfs_cache_max_size, &cache_dir, &log_file).await {
            Ok(c) => c,
            Err(e) => {
                eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(format!("{e:#}")));
                break;
            }
        };

        // espera o mount aparecer (até 20s), responsivo a stop
        let mut mounted = false;
        for _ in 0..40 {
            tokio::select! {
                _ = stop.changed() => {}
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
            if *stop.borrow() {
                break;
            }
            if rclone::is_mounted(&local) {
                mounted = true;
                break;
            }
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
        }

        if *stop.borrow() {
            cleanup_mount(&mut child, &local).await;
            break;
        }
        if !mounted {
            let tail = std::fs::read_to_string(&log_file)
                .map(|l| l.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect::<String>())
                .unwrap_or_default();
            cleanup_mount(&mut child, &local).await;
            let msg = crate::i18n::tr(&cfg.language, "errMountFailed", &[("log", &tail)]);
            eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(msg.clone()));
            eng.notify_error(&key, &crate::i18n::tr(&eng.lang(), "notifMountErrTitle", &[]), &format!("{}/{}: {}", bucket.name, folder, msg.chars().take(200).collect::<String>()));
            // retry com backoff, a menos que stop
            tokio::select! {
                _ = stop.changed() => { if *stop.borrow() { break; } }
                _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
            }
            backoff = (backoff * 2).min(60);
            continue;
        }

        backoff = 5;
        eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "mounted", Some(crate::i18n::tr(&cfg.language, "detailMounted", &[])), None);

        // vigia o processo até stop ou morte inesperada
        let exited = tokio::select! {
            _ = stop.changed() => None,
            r = child.wait() => Some(r),
        };
        if *stop.borrow() {
            cleanup_mount(&mut child, &local).await;
            break;
        }
        let code = exited.map(|r| r.map(|s| s.code().unwrap_or(-1)).unwrap_or(-1));
        let msg = crate::i18n::tr(&cfg.language, "errMountExited", &[("code", &format!("{code:?}"))]);
        eng.set_status(&key, &bucket, &folder, FolderMode::Mount, "error", None, Some(msg.clone()));
        eng.notify_error(&key, &crate::i18n::tr(&eng.lang(), "notifMountDownTitle", &[]), &crate::i18n::tr(&eng.lang(), "notifMountDownBody", &[("bucket", &bucket.name), ("folder", &folder), ("msg", &msg)]));
        rclone::fusermount_unmount(&local);
        tokio::select! {
            _ = stop.changed() => { if *stop.borrow() { break; } }
            _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
        }
        backoff = (backoff * 2).min(60);
    }
    remove_worker(&eng, &key, &my_stop);
}

async fn ensure_unmounted(local: &std::path::Path) {
    for _ in 0..20 {
        let host = rclone::is_mounted(local);
        let cont = rclone::is_mounted_local(local);
        if !host && !cont {
            break;
        }
        if host {
            rclone::fusermount_unmount(local);
        }
        if cont {
            rclone::fusermount_unmount_local(local);
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn cleanup_mount(child: &mut tokio::process::Child, local: &std::path::Path) {
    if let Some(pid) = child.id() {
        rclone::sigterm(pid);
    }
    let waited = tokio::time::timeout(Duration::from_secs(10), child.wait()).await;
    if waited.is_err() {
        let _ = child.kill().await;
    }
    ensure_unmounted(local).await;
}