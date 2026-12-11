use crate::engine::FolderStatus;
use crate::i18n::tr;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager};

pub struct TrayState {
    pub open_item: MenuItem<tauri::Wry>,
    pub pause_item: MenuItem<tauri::Wry>,
    pub openfolder_item: MenuItem<tauri::Wry>,
    pub quit_item: MenuItem<tauri::Wry>,
}

pub fn build(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", tr(lang, "trayOpen", &[]), true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", tr(lang, "trayPause", &[]), true, None::<&str>)?;
    let openfolder = MenuItem::with_id(app, "openfolder", tr(lang, "trayOpenFolder", &[]), true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", tr(lang, "trayQuit", &[]), true, None::<&str>)?;
    let menu: Menu<tauri::Wry> = MenuBuilder::new(app)
        .items(&[&open, &pause, &openfolder, &sep, &quit])
        .build()?;

    app.manage(TrayState {
        open_item: open,
        pause_item: pause,
        openfolder_item: openfolder,
        quit_item: quit,
    });

    let icon = Image::from_bytes(include_bytes!("../icons/tray-idle.png"))?;
    // o tray-icon grava o PNG num temp dir e aponta o theme path do SNI para ele;
    // em sandbox o /tmp é privado e o KDE do host não lê → ícone invisível.
    // Usa dir compartilhado via --filesystem=home.
    let icon_dir = crate::config::state_dir().join("tray-icons");
    let _ = std::fs::create_dir_all(&icon_dir);
    let builder: TrayIconBuilder<tauri::Wry> = TrayIconBuilder::with_id("main");
    let _tray: TrayIcon = builder
        .icon(icon)
        .temp_dir_path(icon_dir)
        .tooltip(format!("Bucket Drive — {}", tr(lang, "stateIdle", &[])))
        .menu(&menu)
        .show_menu_on_left_click(true)
        .build(app)?;
    Ok(())
}

pub fn update(app: &AppHandle, statuses: &[FolderStatus], paused: bool, lang: &str) {
    let any_error = statuses.iter().any(|s| s.state == "error");
    let any_syncing = statuses.iter().any(|s| s.state == "syncing" || s.state == "starting");
    let (icon_bytes, state_key): (&[u8], &str) = if any_error {
        (include_bytes!("../icons/tray-error.png"), "stateError")
    } else if paused {
        (include_bytes!("../icons/tray-paused.png"), "statePaused")
    } else if any_syncing {
        (include_bytes!("../icons/tray-sync.png"), "stateSyncing")
    } else {
        (include_bytes!("../icons/tray-idle.png"), "stateIdle")
    };
    let tooltip = format!("Bucket Drive — {}", tr(lang, state_key, &[]));
    let pause_text = tr(lang, if paused { "trayResume" } else { "trayPause" }, &[]);
    let open_text = tr(lang, "trayOpen", &[]);
    let openfolder_text = tr(lang, "trayOpenFolder", &[]);
    let quit_text = tr(lang, "trayQuit", &[]);

    // GTK/libappindicator NÃO é thread-safe: todas as chamadas de tray rodam
    // serializadas na main thread via run_on_main_thread (evita corrida de
    // Rc/RefCell entre workers e reentrância durante dispatch do menu).
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = app2.tray_by_id("main") {
            if let Ok(img) = Image::from_bytes(icon_bytes) {
                let _ = tray.set_icon(Some(img));
            }
            let _ = tray.set_tooltip(Some(tooltip));
        }
        if let Some(state) = app2.try_state::<TrayState>() {
            let _ = state.pause_item.set_text(pause_text);
            let _ = state.open_item.set_text(open_text);
            let _ = state.openfolder_item.set_text(openfolder_text);
            let _ = state.quit_item.set_text(quit_text);
        }
    });
}