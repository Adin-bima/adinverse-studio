use super::{MAIN_WINDOW, Registry, show_main_window};
use std::sync::Arc;
use tauri::{
    AppHandle, Emitter, Manager,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;

const ID_OPEN: &str = "open";
const ID_MIRROR: &str = "mirror";
/// Window event asking the frontend to swap the sidebar side.
pub const EV_MIRROR: &str = "mirror-layout";
const ID_AUTOSTART: &str = "autostart";
const ID_MCP: &str = "mcp";
const ID_QUIT: &str = "quit";

/// Whether a menu click on the autostart item should enable (true) or disable it.
pub fn autostart_target(currently_enabled: bool) -> bool {
    !currently_enabled
}

/// Keeps the tray icon and its menu items alive for the whole app run.
/// Dropping them on Linux leaves the exported dbusmenu entries without labels.
#[allow(dead_code)]
struct TrayState {
    tray: TrayIcon,
    menu: Menu<tauri::Wry>,
    open: MenuItem<tauri::Wry>,
    mirror: MenuItem<tauri::Wry>,
    autostart: CheckMenuItem<tauri::Wry>,
    mcp: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    sep: PredefinedMenuItem<tauri::Wry>,
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let open = MenuItem::with_id(app, ID_OPEN, "Buka", true, None::<&str>)?;
    let mirror = MenuItem::with_id(app, ID_MIRROR, "Tukar sisi", true, None::<&str>)?;
    let autostart =
        CheckMenuItem::with_id(app, ID_AUTOSTART, "Jalankan saat login", true, enabled, None::<&str>)?;
    let mcp = MenuItem::with_id(app, ID_MCP, "Pasang MCP ke Claude Code", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, ID_QUIT, "Keluar", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &mirror, &autostart, &mcp, &sep, &quit])?;

    let autostart_handle = autostart.clone();
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Herdr Shell")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            ID_OPEN => show_main_window(app),
            ID_MIRROR => {
                let _ = app.emit_to(MAIN_WINDOW, EV_MIRROR, ());
            }
            ID_AUTOSTART => {
                let mgr = app.autolaunch();
                let now = mgr.is_enabled().unwrap_or(false);
                let _ = if autostart_target(now) { mgr.enable() } else { mgr.disable() };
                let _ = autostart.set_checked(mgr.is_enabled().unwrap_or(false));
            }
            ID_MCP => {
                static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                // Releases the flag when dropped, also if the thread never starts.
                struct Busy;
                impl Drop for Busy {
                    fn drop(&mut self) {
                        INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                if INSTALLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                let busy = Busy;
                let app = app.clone();
                let _ = std::thread::Builder::new().spawn(move || {
                    let _busy = busy;
                    use tauri_plugin_notification::NotificationExt;
                    let body = match crate::mcp::install_into_claude_code() {
                        Ok(m) | Err(m) => m,
                    };
                    let _ = app.notification().builder().title("Herdr Shell").body(body).show();
                });
            }
            ID_QUIT => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let reg = app.state::<Arc<Registry>>().inner().clone();
                    let _ = tokio::time::timeout(
                        std::time::Duration::from_secs(3),
                        reg.detach_all(),
                    )
                    .await;
                    app.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = builder.build(app)?;
    app.manage(TrayState {
        tray,
        menu,
        open,
        mirror,
        autostart: autostart_handle,
        mcp,
        quit,
        sep,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{EV_MIRROR, autostart_target};

    #[test]
    fn mirror_event_name_matches_frontend() {
        assert_eq!(EV_MIRROR, "mirror-layout");
    }

    #[test]
    fn toggle_flips_state() {
        assert!(autostart_target(false));
        assert!(!autostart_target(true));
    }
}
