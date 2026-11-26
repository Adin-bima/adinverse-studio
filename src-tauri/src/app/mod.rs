pub mod commands;
pub mod paths;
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
    if let Some(ui) = app.try_state::<Arc<crate::memory::UiActivity>>() {
        ui.set_visible(true);
    }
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

/// Linux notifications with buttons. Each one waits for a click on its own thread, at most
/// `MAX_WAITING` at a time and for at most 10 minutes (then it is closed). Beyond the cap a
/// notification is shown without buttons and nothing waits for it. Notifications without
/// buttons never start a waiting thread.
#[cfg(target_os = "linux")]
mod actionable {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    const MAX_WAITING: usize = 4;
    const WAIT_LIMIT: Duration = Duration::from_secs(600);
    static WAITING: AtomicUsize = AtomicUsize::new(0);

    fn take_slot() -> bool {
        let mut w = WAITING.load(Ordering::SeqCst);
        loop {
            if w >= MAX_WAITING {
                return false;
            }
            match WAITING.compare_exchange_weak(w, w + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return true,
                Err(now) => w = now,
            }
        }
    }

    struct Slot;
    impl Drop for Slot {
        fn drop(&mut self) {
            WAITING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Shows `title`/`body` with `actions`; `on_action` gets the action id (`default` for a
    /// click on the body). False when the cap was reached: shown without buttons, and
    /// `on_action` is dropped.
    pub fn show(
        title: String,
        body: String,
        actions: &'static [(&'static str, &'static str)],
        on_action: impl FnOnce(&str) + Send + 'static,
    ) -> bool {
        let mut n = notify_rust::Notification::new();
        n.appname("herdr-shell").summary(&title).body(&body);
        if !take_slot() {
            // D-Bus is synchronous: keep the caller (often an async worker) free.
            tauri::async_runtime::spawn_blocking(move || {
                let _ = n.show();
            });
            return false;
        }
        for (id, label) in actions {
            n.action(id, label);
        }
        let spawned = std::thread::Builder::new().name("notif-wait".into()).spawn(move || {
            let _slot = Slot;
            let Ok(handle) = n.show() else { return };
            tauri::async_runtime::block_on(async {
                tokio::select! {
                    _ = handle.wait_for_action_async(|r| match r {
                        notify_rust::NotificationResponse::Default => on_action("default"),
                        notify_rust::NotificationResponse::Action(a) => on_action(a),
                        _ => {}
                    }) => {}
                    _ = tokio::time::sleep(WAIT_LIMIT) => handle.close_async().await,
                }
            });
        });
        if spawned.is_err() {
            WAITING.fetch_sub(1, Ordering::SeqCst);
            return false;
        }
        true
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn waiting_threads_are_capped() {
            let base = WAITING.load(Ordering::SeqCst);
            let mut held = Vec::new();
            while take_slot() {
                held.push(Slot);
            }
            assert_eq!(WAITING.load(Ordering::SeqCst), MAX_WAITING);
            assert!(held.len() <= MAX_WAITING - base);
            drop(held);
            assert!(take_slot(), "a closed notification frees its place");
            drop(Slot);
        }
    }
}

pub struct DesktopNotifier {
    pub app: AppHandle,
}

impl Notifier for DesktopNotifier {
    #[cfg(target_os = "linux")]
    fn notify(&self, target: FocusTarget, title: String, body: String) {
        let app = self.app.clone();
        let t = target.clone();
        let waiting = actionable::show(title, body, &[("default", "Buka")], move |action| {
            if action == "default" {
                show_main_window(&app);
                open_target(&app, t);
            }
        });
        if !waiting {
            // No button: activating the window opens the target, as on other platforms.
            self.app.state::<Arc<Registry>>().record_notified(target);
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn notify(&self, target: FocusTarget, title: String, body: String) {
        use tauri_plugin_notification::NotificationExt;
        let _ = self.app.notification().builder().title(title).body(body).show();
        self.app.state::<Arc<Registry>>().record_notified(target);
    }
}

/// Reminder notifications. Linux offers snooze/done actions; other platforms use the plugin
/// (no actions) and remember the target like agent notifications, so snooze and done live in
/// the sidebar there.
pub struct ReminderDesktopNotifier {
    pub app: AppHandle,
}

fn reminder_target(r: &crate::reminders::store::Reminder) -> Option<FocusTarget> {
    let o = &r.origin;
    Some(FocusTarget {
        name: o.session.clone()?,
        workspace_id: o.workspace_id.clone()?,
        pane_id: o.pane_id.clone()?,
    })
}

impl crate::reminders::scheduler::ReminderNotifier for ReminderDesktopNotifier {
    #[cfg(target_os = "linux")]
    fn show(&self, r: &crate::reminders::store::Reminder, missed: bool) {
        use crate::reminders::scheduler::{ReminderService, notification_text};
        let app = self.app.clone();
        let (title, body) = notification_text(r, missed);
        let id = r.id.clone();
        let shown_at = r.at;
        let target = reminder_target(r);
        let t = target.clone();
        let actions = &[("default", "Buka"), ("snooze", "Tunda 10 menit"), ("done", "Selesai")];
        let waiting = actionable::show(title, body, actions, move |action| {
            let svc = app.state::<Arc<ReminderService>>();
            match action {
                "snooze" => {
                    let _ = svc.act_on_shown(&id, shown_at, true);
                }
                "done" => {
                    let _ = svc.act_on_shown(&id, shown_at, false);
                }
                "default" => {
                    show_main_window(&app);
                    if let Some(t) = t {
                        open_target(&app, t);
                    }
                }
                _ => {}
            }
        });
        if !waiting && let Some(t) = target {
            self.app.state::<Arc<Registry>>().record_notified(t);
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn show(&self, r: &crate::reminders::store::Reminder, missed: bool) {
        use tauri_plugin_notification::NotificationExt;
        let (title, body) = crate::reminders::scheduler::notification_text(r, missed);
        let _ = self.app.notification().builder().title(title).body(body).show();
        if let Some(t) = reminder_target(r) {
            self.app.state::<Arc<Registry>>().record_notified(t);
        }
    }

    fn plain(&self, title: &str, body: &str) {
        #[cfg(target_os = "linux")]
        {
            let _ = notify_rust::Notification::new()
                .appname("herdr-shell")
                .summary(title)
                .body(body)
                .show();
        }
        #[cfg(not(target_os = "linux"))]
        {
            use tauri_plugin_notification::NotificationExt;
            let _ = self.app.notification().builder().title(title).body(body).show();
        }
    }
}

/// "Batas tercapai" notification; clicking it shows the window, where the dialog is open.
pub struct LimitDesktopNotifier {
    pub app: AppHandle,
}

impl crate::gate::LimitNotifier for LimitDesktopNotifier {
    #[cfg(target_os = "linux")]
    fn limit_reached(&self, label: &str, reason: &str) {
        let app = self.app.clone();
        let body = format!("{reason}. {label} menunggu keputusan user");
        actionable::show("Batas tercapai".into(), body, &[("default", "Buka")], move |action| {
            if action == "default" {
                show_main_window(&app);
            }
        });
    }

    #[cfg(not(target_os = "linux"))]
    fn limit_reached(&self, label: &str, reason: &str) {
        use tauri_plugin_notification::NotificationExt;
        let body = format!("{reason}. {label} menunggu keputusan user");
        let _ = self.app.notification().builder().title("Batas tercapai").body(body).show();
    }
}
