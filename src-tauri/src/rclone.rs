//! Wrapper do rclone. Toda invocação é isolada do config pessoal do usuário
//! (RCLONE_CONFIG=/dev/null) e recebe o remote por env vars RCLONE_CONFIG_* —
//! credenciais nunca aparecem em argv nem em disco.

use crate::config::{Bucket, FolderMode};
use crate::secrets::Credentials;
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use tokio::process::Command;

pub fn find_rclone(override_path: &str) -> Option<PathBuf> {
    if !override_path.is_empty() {
        let p = crate::config::expand_tilde(override_path);
        if p.is_file() {
            return Some(p);
        }
        return None;
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let p = Path::new(dir).join("rclone");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for cand in [
        dirs::home_dir().map(|h| h.join(".local/bin/rclone")),
        Some(PathBuf::from("/usr/local/bin/rclone")),
    ]
    .into_iter()
    .flatten()
    {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

pub async fn version(rclone: &Path) -> Result<String> {
    let out = Command::new(rclone).arg("version").output().await?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("?").to_string())
}

/// Nome do remote efêmero (env vars): BD + uuid maiúsculo sem hífens.
pub fn remote_name(bucket_id: &str) -> String {
    format!("BD{}", bucket_id.replace('-', "").to_uppercase())
}

pub fn env_for(bucket: &Bucket, creds: &Credentials) -> Vec<(String, String)> {
    let prefix = format!("RCLONE_CONFIG_{}_", remote_name(&bucket.id));
    let mut env = vec![
        (format!("{prefix}TYPE"), "s3".to_string()),
        (format!("{prefix}PROVIDER"), bucket.provider.clone()),
        (format!("{prefix}ACCESS_KEY_ID"), creds.access_key.clone()),
        (format!("{prefix}SECRET_ACCESS_KEY"), creds.secret_key.clone()),
        ("RCLONE_CONFIG".to_string(), "/dev/null".to_string()),
    ];
    if !bucket.region.is_empty() {
        env.push((format!("{prefix}REGION"), bucket.region.clone()));
    }
    if !bucket.endpoint.is_empty() {
        env.push((format!("{prefix}ENDPOINT"), bucket.endpoint.clone()));
        // S3-compatible fora da AWS geralmente precisa de path-style.
        if bucket.provider != "AWS" {
            env.push((format!("{prefix}FORCE_PATH_STYLE"), "true".to_string()));
        }
    }
    env
}

fn remote_path(bucket: &Bucket, subpath: &str) -> String {
    let sub = subpath.trim_matches('/');
    if sub.is_empty() {
        format!("{}:{}", remote_name(&bucket.id), bucket.bucket)
    } else {
        format!("{}:{}/{}", remote_name(&bucket.id), bucket.bucket, sub)
    }
}

/// Lista pastas (dirs-only) de um caminho do bucket via `rclone lsf`.
pub async fn list_dirs(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    subpath: &str,
) -> Result<Vec<String>> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        Command::new(rclone)
            .args(["lsf", &remote_path(bucket, subpath), "--dirs-only", "--format", "p"])
            .envs(env_for(bucket, creds))
            .output(),
    )
    .await
    .context("timeout listando pastas (60s)")??;

    if !out.status.success() {
        return Err(anyhow!(
            "rclone lsf falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut dirs: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim_end_matches('/').to_string())
        .filter(|l| !l.is_empty())
        .collect();
    dirs.sort();
    Ok(dirs)
}

#[derive(Debug, Clone, Copy)]
pub enum ResyncMode {
    Path1,
    Path2,
    Newer,
}

impl ResyncMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Path1 => "path1",
            Self::Path2 => "path2",
            Self::Newer => "newer",
        }
    }
}

#[derive(Debug)]
pub struct BisyncOutcome {
    pub success: bool,
    pub conflicts: bool,
    pub changed: bool,
    /// Cauda do log (para exibir erro na UI).
    pub log_tail: String,
}

/// Roda um bisync (one-shot) para o par local↔remoto.
pub async fn run_bisync(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    local: &Path,
    folder: &str,
    resync: Option<ResyncMode>,
    workdir: &Path,
) -> Result<BisyncOutcome> {
    std::fs::create_dir_all(local)?;
    std::fs::create_dir_all(workdir)?;
    let mut args: Vec<String> = vec![
        "bisync".into(),
        local.to_string_lossy().into_owned(),
        remote_path(bucket, folder),
        "--workdir".into(),
        workdir.to_string_lossy().into_owned(),
        "--conflict-resolve".into(),
        "newer".into(),
        "--conflict-loser".into(),
        "num".into(),
        "--create-empty-src-dirs".into(),
        "--checkers".into(),
        "8".into(),
        "--transfers".into(),
        "4".into(),
        "-v".into(),
    ];
    if let Some(mode) = resync {
        args.push("--resync".into());
        args.push("--resync-mode".into());
        args.push(mode.as_str().into());
    }

    let out = Command::new(rclone)
        .args(&args)
        .envs(env_for(bucket, creds))
        .output()
        .await
        .context("falha executando rclone bisync")?;

    let mut log = String::from_utf8_lossy(&out.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&out.stderr));
    let lower = log.to_lowercase();
    let conflicts = lower.contains("conflict");
    let changed = log.lines().any(|l| {
        l.contains(": Copied") || l.contains(": Moved") || l.contains(": Deleted") || l.contains("Transferred:")
    });
    let tail: String = log.chars().rev().take(6000).collect::<Vec<_>>().into_iter().rev().collect();

    Ok(BisyncOutcome {
        success: out.status.success(),
        conflicts,
        changed,
        log_tail: tail,
    })
}

/// Spawn de um `rclone mount` (processo longo, um por pasta em modo mount).
pub async fn spawn_mount(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    local: &Path,
    folder: &str,
    vfs_max_size: &str,
    cache_dir: &Path,
    log_file: &Path,
) -> Result<tokio::process::Child> {
    std::fs::create_dir_all(local)?;
    if let Some(p) = log_file.parent() {
        std::fs::create_dir_all(p)?;
    }
    let child = Command::new(rclone)
        .args([
            "mount",
            &remote_path(bucket, folder),
            &local.to_string_lossy(),
            "--vfs-cache-mode",
            "full",
            "--vfs-cache-max-size",
            vfs_max_size,
            "--vfs-cache-max-age",
            "24h",
            "--dir-cache-time",
            "1h",
            "--buffer-size",
            "32M",
            "--vfs-read-chunk-size",
            "64M",
            "--cache-dir",
            &cache_dir.to_string_lossy(),
            "--log-file",
            &log_file.to_string_lossy(),
            "--log-level",
            "INFO",
        ])
        .envs(env_for(bucket, creds))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(false)
        .spawn()
        .context("falha spawnando rclone mount")?;
    Ok(child)
}

pub fn sigterm(pid: u32) {
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
}

pub fn is_mounted(path: &Path) -> bool {
    let needle = path.to_string_lossy().replace(' ', "\\040");
    std::fs::read_to_string("/proc/mounts")
        .map(|m| m.lines().any(|l| l.split_whitespace().nth(1) == Some(&needle)))
        .unwrap_or(false)
}

pub fn fusermount_unmount(path: &Path) {
    let _ = std::process::Command::new("fusermount3")
        .arg("-u")
        .arg(path)
        .output();
}

pub fn mode_label(m: FolderMode) -> &'static str {
    match m {
        FolderMode::Sync => "sync",
        FolderMode::Mount => "mount",
    }
}