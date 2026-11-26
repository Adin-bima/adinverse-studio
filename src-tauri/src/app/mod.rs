pub mod commands;
pub mod persist;
pub mod registry;
pub mod tray;

pub use registry::{Emitter, FocusTarget, Notifier, Registry};

use serde_json::Value;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

pub const MAIN_WINDOW: &str = "main";

impl Emitter for AppHandle {
    fn emit(&self, event: &str, payload: Value) {
        let _ = tauri::Emitter::emit(self, event, payload);
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN_WINDOW) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Opens `target` in the GUI and in herdr.
pub fn open_target(app: &AppHandle, target: FocusTarget) {
    let reg = app.state::<Arc<Registry>>().inner().clone();
    tauri::async_runtime::spawn(async move { reg.focus_target(target).await });
}

pub struct DesktopNotifier {
    pub app: AppHandle,
}

impl Notifier for DesktopNotifier {
    #[cfg(target_os = "linux")]
    fn notify(&self, target: FocusTarget, title: String, body: String) {
        let app = self.app.clone();
        // wait_for_action blocks until the notification is acted on or closed.
        std::thread::spawn(move || {
            let shown = notify_rust::Notification::new()
                .appname("herdr-shell")
                .summary(&title)
                .body(&body)
                .action("default", "Buka")
                .show();
            let Ok(handle) = shown else { return };
            handle.wait_for_action(|action| {
                if action == "default" {
                    show_main_window(&app);
                    open_target(&app, target);
                }
            });
        });
    }

    #[cfg(not(target_os = "linux"))]
    fn notify(&self, target: FocusTarget, title: String, body: String) {
        use tauri_plugin_notification::NotificationExt;
        let _ = self.app.notification().builder().title(title).body(body).show();
        self.app.state::<Arc<Registry>>().record_notified(target);
    }
}
