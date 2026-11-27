use super::render::RenderMode;
use super::{MAIN_WINDOW, Registry, show_main_window};
use std::sync::Arc;
use tauri::{
    AppHandle, Emitter, Manager,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;

const ID_OPEN: &str = "open";
const ID_MIRROR: &str = "mirror";
/// Window event asking the frontend to swap the sidebar side.
pub const EV_MIRROR: &str = "mirror-layout";
const ID_AUTOSTART: &str = "autostart";
const ID_MCP: &str = "mcp";
/// Window event opening the "Pasang MCP" dialog.
pub const EV_MCP_INSTALL: &str = "mcp-install-open";
const ID_QUIT: &str = "quit";
const ID_SETTINGS: &str = "settings";
const ID_RENDER_PREFIX: &str = "render:";
/// Window event asking the frontend to open the settings dialog.
pub const EV_SETTINGS: &str = "open-settings";
/// Window event carrying the render mode id picked in the tray.
pub const EV_RENDER_MODE: &str = "render-mode-pick";

/// Tray menu id of a render mode item.
pub fn render_item_id(mode: RenderMode) -> String {
    format!("{ID_RENDER_PREFIX}{}", mode.id())
}

/// The render mode a tray menu id stands for; `None` for any other id.
pub fn render_mode_of_id(id: &str) -> Option<RenderMode> {
    let rest = id.strip_prefix(ID_RENDER_PREFIX)?;
    RenderMode::ALL.into_iter().find(|m| m.id() == rest)
}

/// Checks `mode` (radio behaviour) in the tray submenu; a no-op off Linux.
pub fn set_render_checked(app: &AppHandle, mode: RenderMode) {
    if let Some(state) = app.try_state::<TrayState>() {
        for (m, item) in &state.render_items {
            let _ = item.set_checked(*m == mode);
        }
    }
}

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
    settings: MenuItem<tauri::Wry>,
    render_menu: Option<Submenu<tauri::Wry>>,
    render_items: Vec<(RenderMode, CheckMenuItem<tauri::Wry>)>,
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let open = MenuItem::with_id(app, ID_OPEN, "Buka", true, None::<&str>)?;
    let mirror = MenuItem::with_id(app, ID_MIRROR, "Tukar sisi", true, None::<&str>)?;
    let autostart =
        CheckMenuItem::with_id(app, ID_AUTOSTART, "Jalankan saat login", true, enabled, None::<&str>)?;
    let mcp = MenuItem::with_id(app, ID_MCP, "Pasang MCP…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, ID_QUIT, "Keluar", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let settings = MenuItem::with_id(app, ID_SETTINGS, "Pengaturan…", true, None::<&str>)?;
    let mut render_items = Vec::new();
    let mut render_menu = None;
    if cfg!(target_os = "linux") {
        let current = crate::control::cli_data_dir()
            .map(|d| super::render::read_mode(&d.join(super::persist::STATE_FILE)))
            .unwrap_or(RenderMode::Default);
        for m in RenderMode::ALL {
            let item = CheckMenuItem::with_id(app, render_item_id(m), m.label(), true, m == current, None::<&str>)?;
            render_items.push((m, item));
        }
        let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
            render_items.iter().map(|(_, i)| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
        render_menu = Some(Submenu::with_items(app, "Mode render (Linux)", true, &refs)?);
    }
    let menu = Menu::with_items(app, &[&open, &mirror, &autostart, &mcp, &settings])?;
    if let Some(sub) = &render_menu {
        menu.append(sub)?;
    }
    menu.append(&sep)?;
    menu.append(&quit)?;

    let autostart_handle = autostart.clone();
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Adinverse Studio")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            ID_OPEN => show_main_window(app),
            ID_SETTINGS => {
                show_main_window(app);
                let _ = app.emit_to(MAIN_WINDOW, EV_SETTINGS, ());
            }
            id if render_mode_of_id(id).is_some() => {
                let mode = render_mode_of_id(id).unwrap_or(RenderMode::Default);
                set_render_checked(app, mode);
                // Saved here too: with a dead webview nothing else would write the pick.
                let reg = app.state::<Arc<Registry>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = reg.set_render_mode(mode.id()).await {
                        eprintln!("render mode: {e}");
                    }
                });
                let _ = app.emit_to(MAIN_WINDOW, EV_RENDER_MODE, mode.id());
            }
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
                show_main_window(app);
                let _ = app.emit_to(MAIN_WINDOW, EV_MCP_INSTALL, ());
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
        settings,
        render_menu,
        render_items,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        EV_MCP_INSTALL, EV_MIRROR, EV_RENDER_MODE, EV_SETTINGS, autostart_target, render_item_id, render_mode_of_id,
    };
    use crate::app::render::RenderMode;

    #[test]
    fn render_menu_ids_round_trip() {
        for m in RenderMode::ALL {
            assert_eq!(render_mode_of_id(&render_item_id(m)), Some(m));
        }
        assert_eq!(render_mode_of_id("render:gpu"), None);
        assert_eq!(render_mode_of_id("quit"), None);
    }

    #[test]
    fn event_names_match_frontend() {
        assert_eq!((EV_SETTINGS, EV_RENDER_MODE), ("open-settings", "render-mode-pick"));
    }

    #[test]
    fn mirror_event_name_matches_frontend() {
        assert_eq!(EV_MIRROR, "mirror-layout");
        assert_eq!(EV_MCP_INSTALL, "mcp-install-open");
    }

    #[test]
    fn toggle_flips_state() {
        assert!(autostart_target(false));
        assert!(!autostart_target(true));
    }
}
