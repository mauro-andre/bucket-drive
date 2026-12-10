use crate::engine::FolderStatus;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager};

pub struct TrayState {
    pub pause_item: MenuItem<tauri::Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Abrir configuração", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pausar sincronização", true, None::<&str>)?;
    let openfolder = MenuItem::with_id(app, "openfolder", "Abrir pasta local", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu: Menu<tauri::Wry> = MenuBuilder::new(app)
        .items(&[&open, &pause, &openfolder, &sep, &quit])
        .build()?;

    app.manage(TrayState { pause_item: pause });

    let icon = Image::from_bytes(include_bytes!("../icons/tray-idle.png"))?;
    let _tray: TrayIcon = TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Bucket Drive — idle")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .build(app)?;
    Ok(())
}

pub fn update(app: &AppHandle, statuses: &[FolderStatus], paused: bool) {
    let Some(tray) = app.tray_by_id("main") else { return };

    let any_error = statuses.iter().any(|s| s.state == "error");
    let any_syncing = statuses.iter().any(|s| s.state == "syncing" || s.state == "starting");
    let (icon_bytes, label) = if any_error {
        (include_bytes!("../icons/tray-error.png").as_slice(), "erro")
    } else if paused {
        (include_bytes!("../icons/tray-paused.png").as_slice(), "pausado")
    } else if any_syncing {
        (include_bytes!("../icons/tray-sync.png").as_slice(), "sincronizando")
    } else {
        (include_bytes!("../icons/tray-idle.png").as_slice(), "idle")
    };

    if let Ok(img) = Image::from_bytes(icon_bytes) {
        let _ = tray.set_icon(Some(img));
    }
    let _ = tray.set_tooltip(Some(format!("Bucket Drive — {label}")));

    if let Some(state) = app.try_state::<TrayState>() {
        let _ = state.pause_item.set_text(if paused {
            "Retomar sincronização"
        } else {
            "Pausar sincronização"
        });
    }
}