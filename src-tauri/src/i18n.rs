//! Catálogo de strings do backend (notificações, erros, tray).
//! Idioma vem da config (detectado do SO na primeira execução).

pub fn tr(lang: &str, key: &str, params: &[(&str, &str)]) -> String {
    let pt = lang == "pt-BR";
    let t: &str = match key {
        "trayOpen" => if pt { "Abrir configuração" } else { "Open settings" },
        "trayPause" => if pt { "Pausar sincronização" } else { "Pause syncing" },
        "trayResume" => if pt { "Retomar sincronização" } else { "Resume syncing" },
        "trayOpenFolder" => if pt { "Abrir pasta local" } else { "Open local folder" },
        "trayQuit" => if pt { "Sair" } else { "Quit" },
        "stateIdle" => if pt { "idle" } else { "idle" },
        "statePaused" => if pt { "pausado" } else { "paused" },
        "stateSyncing" => if pt { "sincronizando" } else { "syncing" },
        "stateError" => if pt { "erro" } else { "error" },
        "notifBaselineTitle" => if pt { "Bucket Drive — baseline" } else { "Bucket Drive — baseline" },
        "notifBaselineBody" => if pt { "{bucket}/{folder}: primeira sincronização concluída." } else { "{bucket}/{folder}: first sync completed." },
        "notifConflictTitle" => if pt { "Bucket Drive — conflito resolvido" } else { "Bucket Drive — conflict resolved" },
        "notifConflictBody" => if pt { "{bucket}/{folder}: conflito resolvido pelo mais recente; perdedor renomeado (.conflictN)." } else { "{bucket}/{folder}: conflict resolved by newest; loser renamed (.conflictN)." },
        "notifCycleTitle" => if pt { "Bucket Drive — sync concluído" } else { "Bucket Drive — sync completed" },
        "notifCycleBody" => if pt { "{n} pasta(s) com mudanças sincronizadas." } else { "{n} folder(s) with changes synced." },
        "notifCycleConflicts" => if pt { " {n} conflito(s) resolvido(s) pelo mais recente." } else { " {n} conflict(s) resolved by newest." },
        "notifSyncErrTitle" => if pt { "Bucket Drive — erro de sync" } else { "Bucket Drive — sync error" },
        "notifMountErrTitle" => if pt { "Bucket Drive — erro de mount" } else { "Bucket Drive — mount error" },
        "notifMountDownTitle" => if pt { "Bucket Drive — mount caiu" } else { "Bucket Drive — mount dropped" },
        "notifMountDownBody" => if pt { "{bucket}/{folder}: {msg}; tentando remontar." } else { "{bucket}/{folder}: {msg}; retrying mount." },
        "errMissingLocal" => if pt { "pasta local '{path}' não existe — renomeada/movida? Atualize o caminho (✎ mudar) ou desative a pasta." } else { "local folder '{path}' does not exist — renamed/moved? Update the path (✎ change) or disable the folder." },
        "errRcloneNotFound" => if pt { "rclone não encontrado (instale ou configure o caminho)" } else { "rclone not found (install it or configure the path)" },
        "errMountNotEmpty" => if pt { "pasta local '{path}' não está vazia — mount exige pasta vazia (os dados estão seguros no bucket)" } else { "local folder '{path}' is not empty — mount requires an empty folder (data is safe in the bucket)" },
        "errMountNoDesc" => if pt { "mount não pode ter pastas ativas dentro — desative os descendentes primeiro" } else { "mount cannot have active folders inside — deactivate descendants first" },
        "errCovered" => if pt { "'{path}' está coberto por '{anc}'" } else { "'{path}' is covered by '{anc}'" },
        "errBucketNotFound" => if pt { "bucket não encontrado" } else { "bucket not found" },
        "errInvalidPath" => if pt { "caminho inválido" } else { "invalid path" },
        "errInvalidOption" => if pt { "opção inválida" } else { "invalid option" },
        "errRequiredFields" => if pt { "nome e bucket são obrigatórios" } else { "name and bucket are required" },
        "errRequiredKeys" => if pt { "access key e secret key são obrigatórias" } else { "access key and secret key are required" },
        "errSyncFailed" => if pt { "bisync falhou:\n{log}" } else { "bisync failed:\n{log}" },
        "errMountFailed" => if pt { "mount não subiu:\n{log}" } else { "mount did not come up:\n{log}" },
        "errMountExited" => if pt { "processo rclone mount terminou (código {code})" } else { "rclone mount process exited (code {code})" },
        "detailBaseline" => if pt { "baseline estabelecido" } else { "baseline established" },
        "detailConflicts" => if pt { "conflitos resolvidos (newer)" } else { "conflicts resolved (newer)" },
        "detailSynced" => if pt { "sincronizado" } else { "synced" },
        "detailNoChanges" => if pt { "sem mudanças" } else { "no changes" },
        "detailMounted" => if pt { "on-demand (VFS full)" } else { "on-demand (VFS full)" },
        "coveredSubtree" => if pt { "coberto por '{anc}' (+ subpastas)" } else { "covered by '{anc}' (+ subfolders)" },
        "coveredMount" => if pt { "dentro do mount '{anc}' — nada pode sincronizar dentro de um mount" } else { "inside mount '{anc}' — nothing can sync inside a mount" },
        "bulkCoveredBySel" => if pt { "coberto por outro item da seleção" } else { "covered by another selection item" },
        _ => key,
    };
    let mut s = t.to_string();
    for (k, v) in params {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}