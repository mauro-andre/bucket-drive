#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod config;
mod engine;
mod i18n;
mod rclone;
mod secrets;
mod tray;

use std::sync::Arc;
use tauri::Manager;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            // segunda chamada (login + clique manual): foca a janela existente
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
                let _ = w.set_always_on_top(true); // TEMP diagnóstico de rendering
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let cfg = config::load();
            let lang = cfg.language.clone();
            let engine = engine::Engine::new(app.handle().clone(), cfg);

            tauri::async_runtime::block_on(secrets::init());
            tray::build(app.handle(), &lang)?;

            app.manage(Arc::clone(&engine));
            let eng = Arc::clone(&engine);
            tauri::async_runtime::spawn(async move {
                eng.start();
            });

            // fechar a janela esconde (app vive na tray); sair só pelo menu
            if let Some(win) = app.get_webview_window("main") {
                log::error!("WEBVIEW-URL-inicial: {:?}", win.url());
                let w2 = win.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    log::error!("WEBVIEW-URL-5s: {:?}", w2.url());
                    let _ = w2.eval("window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('probe',{msg:'eval-ok url:'+location.href}) : (document.title='NOINTERNALS')");
                });
                win.on_page_load(|_w, payload| {
                    log::error!("PAGELOAD: url={} event={:?}", payload.url(), payload.event());
                });
                let w = win.clone();
                win.on_window_event(move |ev| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                        api.prevent_close();
                        let _ = w.hide();
                    }
                });
            }
            Ok(())
        })
        .on_menu_event(|app, ev| {
            let engine = app.state::<Arc<engine::Engine>>();
            match ev.id().as_ref() {
                "open" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                }
                "pause" => {
                    // fora do dispatch do evento da tray: atualizar o ícone
                    // reentrante aqui causa panic (RefCell already borrowed)
                    let eng = Arc::clone(&engine);
                    tauri::async_runtime::spawn(async move {
                        eng.toggle_pause();
                    });
                }
                "openfolder" => {
                    let _ = commands::open_local(app.state::<Arc<engine::Engine>>(), None);
                }
                "quit" => {
                    let eng = Arc::clone(&engine);
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        eng.shutdown().await;
                        handle.exit(0);
                    });
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::probe,
            commands::get_rclone_info,
            commands::get_config,
            commands::save_settings,
            commands::list_buckets,
            commands::add_bucket,
            commands::set_bucket_local_path,
            commands::remove_bucket,
            commands::list_folders,
            commands::folder_sizes,
            commands::set_folder,
            commands::set_folders_bulk,
            commands::sync_now,
            commands::get_statuses,
            commands::toggle_pause,
            commands::open_local,
        ])
        .run(tauri::generate_context!())
        .expect("erro iniciando Bucket Drive");
}