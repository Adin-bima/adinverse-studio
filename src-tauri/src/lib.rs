pub mod app;
pub mod herdr;
pub mod model;
pub mod notify;
pub mod pty;

use app::{DesktopNotifier, Registry, commands};
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            let notifier = Arc::new(DesktopNotifier { app: handle.clone() });
            app.manage(Registry::new(None, data_dir, Arc::new(handle), notifier));
            app::tray::init(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
            if let WindowEvent::Focused(focused) = event {
                let reg = window.state::<Arc<Registry>>();
                if let Some(target) = reg.window_focus_changed(*focused) {
                    app::open_target(window.app_handle(), target);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_sessions,
            commands::load_persisted,
            commands::save_persisted,
            commands::attach,
            commands::detach,
            commands::create_session,
            commands::stop_session,
            commands::pty_write,
            commands::pty_resize,
            commands::herdr_call,
            commands::set_active_session,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                app::show_main_window(app);
                if let Some(target) = app.state::<Arc<Registry>>().app_activated() {
                    app::open_target(app, target);
                }
            }
            let _ = (app, event);
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        assert_eq!(1 + 1, 2);
    }
}
