//! Wrapper do rclone. Toda invocação é isolada do config pessoal do usuário
//! (RCLONE_CONFIG=/dev/null) e recebe o remote por env vars RCLONE_CONFIG_* —
//! credenciais nunca aparecem em argv nem em disco.

use crate::config::{Bucket, FolderScope};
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
    let sub = if subpath == crate::config::ROOT { "" } else { subpath.trim_matches('/') };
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

/// Lista arquivos (não-dirs) de um caminho do bucket via `rclone lsf`.
pub async fn list_files(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    subpath: &str,
) -> Result<Vec<String>> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        Command::new(rclone)
            .args(["lsf", &remote_path(bucket, subpath), "--files-only", "--format", "p"])
            .envs(env_for(bucket, creds))
            .output(),
    )
    .await
    .context("timeout listando arquivos (60s)")??;
    if !out.status.success() {
        return Err(anyhow!(
            "rclone lsf falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.to_string())
        .filter(|l| !l.is_empty())
        .collect();
    files.sort();
    Ok(files)
}

/// Tamanho (bytes, objetos) de um caminho do bucket via `rclone size --json`.
pub async fn size(rclone: &Path, bucket: &Bucket, creds: &Credentials, subpath: &str) -> Result<(u64, u64)> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(180),
        Command::new(rclone)
            .args(["size", &remote_path(bucket, subpath), "--json"])
            .envs(env_for(bucket, creds))
            .output(),
    )
    .await
    .context("timeout rclone size (180s)")??;
    if !out.status.success() {
        return Err(anyhow!(
            "rclone size falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    Ok((v["bytes"].as_u64().unwrap_or(0), v["count"].as_u64().unwrap_or(0)))
}

#[derive(Debug, Clone, Copy)]
pub enum ResyncMode {
    #[allow(dead_code)] // reservado: local vence (uso futuro)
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

/// Filtros do escopo "só esta pasta": diretórios invisíveis dos dois lados,
/// apenas arquivos diretos do nível. Primeiro match vence.
const FOLDER_FILTERS: [&str; 6] = ["--filter", "- **/", "--filter", "+ /*", "--filter", "- **"];

/// Roda um bisync (one-shot) para o par local↔remoto.
pub async fn run_bisync(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    local: &Path,
    folder: &str,
    scope: FolderScope,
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
        "--checkers".into(),
        "8".into(),
        "--transfers".into(),
        "4".into(),
        "-v".into(),
    ];
    match scope {
        FolderScope::Folder => args.extend(FOLDER_FILTERS.iter().map(|s| s.to_string())),
        FolderScope::Subtree => args.push("--create-empty-src-dirs".into()),
    }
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
    // Só operações reais em arquivos contam como mudança. O resumo de stats
    // ("Transferred: 0 B / 0 B") aparece SEMPRE com -v, mesmo sem mudanças.
    let changed = log.lines().any(|l| {
        l.contains(": Copied") || l.contains(": Moved") || l.contains(": Deleted") || l.contains(": Renamed")
    });
    let tail: String = log.chars().rev().take(6000).collect::<Vec<_>>().into_iter().rev().collect();

    Ok(BisyncOutcome {
        success: out.status.success(),
        conflicts,
        changed,
        log_tail: tail,
    })
}

/// Dentro de container (toolbox/flatpak)? Mounts FUSE precisam rodar no host,
/// senão ficam presos no mount namespace do container (pasta "vazia" no host).
pub fn in_container() -> bool {
    Path::new("/run/.containerenv").exists() || Path::new("/.flatpak-info").exists()
}

/// Em Flatpak, o mount roda no host usando o rclone EMPACOTADO (caminho host-side
/// do /app), sem depender de rclone instalado na máquina.
pub fn mount_rclone_path(default: &Path) -> PathBuf {
    if Path::new("/.flatpak-info").exists() {
        if let Ok(id) = std::env::var("FLATPAK_ID") {
            // o sandbox não enxerga o install dir do Flatpak: valida no host
            let mut candidates = vec![];
            if let Some(home) = dirs::home_dir() {
                candidates.push(home.join(format!(
                    ".local/share/flatpak/app/{id}/current/active/files/bin/rclone"
                )));
            }
            candidates.push(PathBuf::from(format!(
                "/var/lib/flatpak/app/{id}/current/active/files/bin/rclone"
            )));
            for p in candidates {
                let ok = std::process::Command::new("flatpak-spawn")
                    .args(["--host", "test", "-f", &p.to_string_lossy()])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok {
                    return p;
                }
            }
        }
    }
    default.to_path_buf()
}

fn flatpak_spawn() -> Option<&'static str> {
    if in_container() && Path::new("/usr/bin/flatpak-spawn").is_file() {
        Some("/usr/bin/flatpak-spawn")
    } else {
        None
    }
}

/// Spawn de um `rclone mount` (processo longo, um por pasta em modo mount).
/// Em container, roda no host via flatpak-spawn --host (env vars são encaminhadas;
/// --watch-bus mata o rclone do host se o app morrer; SIGTERM é encaminhado).
pub async fn spawn_mount(
    rclone: &Path,
    bucket: &Bucket,
    creds: &Credentials,
    local: &Path,
    folder: &str,
    scope: FolderScope,
    vfs_max_size: &str,
    cache_dir: &Path,
    log_file: &Path,
) -> Result<tokio::process::Child> {
    std::fs::create_dir_all(local)?;
    if let Some(p) = log_file.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut mount_args: Vec<String> = vec![
        "mount".into(),
        remote_path(bucket, folder),
        local.to_string_lossy().into_owned(),
        "--vfs-cache-mode".into(),
        "full".into(),
        "--vfs-cache-max-size".into(),
        vfs_max_size.into(),
        "--vfs-cache-max-age".into(),
        "24h".into(),
        "--dir-cache-time".into(),
        "1h".into(),
        "--buffer-size".into(),
        "32M".into(),
        "--vfs-read-chunk-size".into(),
        "64M".into(),
        "--cache-dir".into(),
        cache_dir.to_string_lossy().into_owned(),
        "--log-file".into(),
        log_file.to_string_lossy().into_owned(),
        "--log-level".into(),
        "INFO".into(),
    ];
    if scope == FolderScope::Folder {
        mount_args.extend(FOLDER_FILTERS.iter().map(|s| s.to_string()));
    }
    let mut cmd = match flatpak_spawn() {
        Some(spawn) => {
            // --env-fd: env vars (incl. credenciais) via FD, nunca em argv.
            let mut fds = [0i32; 2];
            if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
                return Err(anyhow!("pipe para --env-fd falhou"));
            }
            let (read_fd, write_fd) = (fds[0], fds[1]);
            let mut blob = String::new();
            for (k, v) in env_for(bucket, creds) {
                blob.push_str(&k);
                blob.push('=');
                blob.push_str(&v);
                blob.push('\0');
            }
            let bytes = blob.as_bytes();
            let mut written = 0usize;
            while written < bytes.len() {
                let n = unsafe {
                    libc::write(
                        write_fd,
                        bytes[written..].as_ptr() as *const libc::c_void,
                        bytes.len() - written,
                    )
                };
                if n <= 0 {
                    break;
                }
                written += n as usize;
            }
            unsafe { libc::close(write_fd) };
            let mut c = Command::new(spawn);
            c.arg("--host")
                .arg("--watch-bus")
                .arg(format!("--env-fd={read_fd}"))
                .arg(mount_rclone_path(rclone).to_string_lossy().into_owned());
            // FD do pipe é herdável (sem CLOEXEC); fecha no pai após o spawn.
            let child = c
                .args(&mount_args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(false)
                .spawn();
            unsafe { libc::close(read_fd) };
            return child.context("falha spawnando rclone mount no host");
        }
        None => Command::new(rclone),
    };
    let child = cmd
        .args(&mount_args)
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

/// Mount visível no namespace do HOST (onde o usuário vê os arquivos).
pub fn is_mounted(path: &Path) -> bool {
    let needle = format!(" {} ", path.to_string_lossy().replace(' ', "\\040"));
    if let Some(spawn) = flatpak_spawn() {
        return std::process::Command::new(spawn)
            .args(["--host", "grep", "-F", &needle, "/proc/mounts"])
            .output()
            .map(|o| o.status.success() && !o.stdout.is_empty())
            .unwrap_or(false);
    }
    is_mounted_local(path)
}

/// Mount no namespace local (dentro do container, pode ser órfão de versão antiga).
pub fn is_mounted_local(path: &Path) -> bool {
    let needle = path.to_string_lossy().replace(' ', "\\040");
    std::fs::read_to_string("/proc/mounts")
        .map(|m| m.lines().any(|l| l.split_whitespace().nth(1) == Some(&needle)))
        .unwrap_or(false)
}

pub fn fusermount_unmount(path: &Path) {
    if let Some(spawn) = flatpak_spawn() {
        let _ = std::process::Command::new(spawn)
            .args(["--host", "fusermount3", "-u", &path.to_string_lossy()])
            .output();
    } else {
        fusermount_unmount_local(path);
    }
}

pub fn fusermount_unmount_local(path: &Path) {
    let _ = std::process::Command::new("fusermount3")
        .arg("-u")
        .arg(path)
        .output();
}