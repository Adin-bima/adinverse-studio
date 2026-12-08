pub mod cli;
pub mod control;
pub mod datafile;
pub mod gate;
pub mod inbox;
pub mod reminders;
pub mod app;
pub mod git;
pub mod favorites;
pub mod fs;
pub mod herdr;
pub mod mcp;
pub mod memory;
pub mod migrate;
pub mod model;
pub mod notify;
pub mod pty;
pub mod watch;
pub mod queue;
pub mod studio;
pub mod team;

use app::{DesktopNotifier, Registry, commands};
use serde_json::json;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

fn notify_desktop(body: &str) {
    notify_desktop_titled("Adinverse Studio", body);
}

fn notify_desktop_titled(title: &str, body: &str) {
    #[cfg(target_os = "linux")]
    let _ = notify_rust::Notification::new().appname("adinverse-studio").summary(title).body(body).show();
    #[cfg(not(target_os = "linux"))]
    eprintln!("{title}: {body}");
}

/// Once, in the background, after the data migration finished: moves the legacy
/// `herdr-shell` MCP entries over, then marks it done. Definite failures are reported in the
/// notice and still mark it done; transient ones (timeout, spawn error) leave it for the next start.
fn spawn_mcp_migration(data_dir: std::path::PathBuf) {
    // No data marker yet (migration failed or deferred): marking MCP done now would mark
    // the data migration done too.
    if !migrate::mcp_pending(&data_dir) {
        return;
    }
    std::thread::spawn(move || {
        let results = match mcp::migrate_legacy_entries() {
            Ok(r) => r,
            Err(e) => {
                // Nothing was touched; try again at the next start.
                eprintln!("migrasi MCP ditunda: {e}");
                return;
            }
        };
        if let Some((title, body)) = mcp::migration_notice(&results) {
            notify_desktop_titled(&title, &body);
        }
        // A transient failure (timeout, spawn error) keeps the marker unset: next start retries.
        if mcp::migration_final(&results)
            && let Err(e) = migrate::mark_mcp_done(&data_dir)
        {
            eprintln!("penanda migrasi MCP gagal ditulis: {e}");
        }
    });
}

fn startup_migration() {
    // Only Linux can show the "close the old app" notification; elsewhere never wait.
    #[cfg(target_os = "linux")]
    let prepare = migrate::prepare_default;
    #[cfg(not(target_os = "linux"))]
    let prepare = || migrate::prepare_default_with(|| false);
    let result = migrate::wait_for_legacy(
        || prepare().unwrap_or_else(|| Err(std::io::Error::other("folder data aplikasi tidak ditemukan"))),
        || notify_desktop("Herdr Shell lama masih berjalan. Keluar lewat menu tray Herdr Shell (Keluar), Adinverse Studio akan terbuka sendiri."),
        std::thread::sleep,
    );
    if let Err(e) = result {
        eprintln!("migrasi data gagal: {e}");
        notify_desktop(&format!("Migrasi dari Herdr Shell gagal: {e}. Dicoba lagi saat app dibuka berikutnya."));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before anything touches the data dir: copy the legacy "Herdr Shell" data once,
    // waiting for a still-running legacy app to close.
    startup_migration();
    tauri::Builder::default()
        // Must be the first plugin: a second GUI launch focuses the running window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            app::show_main_window(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            app::nav::build_main_window(app)?;
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            control::ensure_private_dir(&data_dir)?;
            spawn_mcp_migration(data_dir.clone());
            let inbox = inbox::Inbox::new(&data_dir, Arc::new(handle.clone()));
            app.manage(inbox.clone());
            let notifier = Arc::new(DesktopNotifier { app: handle.clone(), inbox: inbox.clone() });
            let emitter = handle.clone();
            let heads = git::HeadWatch::new(Arc::new(move |path, branch| {
                app::Emitter::emit(&emitter, app::registry::EV_BRANCH, json!({"path": path, "branch": branch}));
            }));
            app.manage(heads.map_err(|e| eprintln!("head watch: {e}")).ok());
            app.manage(Registry::new(None, data_dir.clone(), Arc::new(handle.clone()), notifier));
            app.manage(crate::fs::table::cache::TableCache::default());
            let reminders = reminders::scheduler::ReminderService::new(
                &data_dir,
                Arc::new(app::ReminderDesktopNotifier { app: handle.clone(), inbox: inbox.clone() }),
                Arc::new(handle.clone()),
                Arc::new(reminders::scheduler::SystemClock),
            );
            app.manage(reminders.clone());
            {
                let _rt = tauri::async_runtime::handle().inner().enter();
                let name = control::control_name(&data_dir, &control::current_user());
                let history = Arc::new(memory::History::default());
                let reg = app.state::<Arc<Registry>>().inner().clone();
                let ui = Arc::new(memory::UiActivity::default());
                app.manage(ui.clone());
                let limits = memory::SharedLimits::new(&data_dir);
                let (_sampler, rx) = memory::spawn_sampler(
                    reg.clone(),
                    Arc::new(handle.clone()),
                    reminders.clone(),
                    history.clone(),
                    ui,
                    limits.clone(),
                );
                let gate = gate::GateService::new(rx.clone(), Arc::new(handle.clone()), data_dir.clone());
                gate.refresh_pools();
                gate.set_shared_limits(limits);
                gate.set_notifier(Arc::new(app::LimitDesktopNotifier { app: handle.clone(), inbox: inbox.clone() }));
                gate.set_pane_source(reg.clone());
                gate.spawn_watch();
                app.manage(gate.clone());
                let queue = queue::scheduler::QueueService::new(&data_dir, Arc::new(handle.clone()));
                queue.set_alert(reminders.clone());
                queue.set_inbox(inbox.clone());
                app.manage(queue.clone());
                let total_mb = memory::total_ram_mb();
                let studio = studio::state::StudioSettings::new(data_dir.clone(), total_mb);
                app.manage(studio.clone());
                queue::scheduler::Scheduler {
                    svc: queue.clone(),
                    gate: gate.clone(),
                    api: reg.clone(),
                    panes: reg.clone(),
                    notifier: reminders.clone(),
                    sample: rx.clone(),
                    studio: studio.clone(),
                }
                .spawn();
                let teams = team::service::TeamService::new(
                    &data_dir,
                    gate.clone(),
                    reg.clone(),
                    reg.clone(),
                    studio.clone(),
                    Arc::new(handle.clone()),
                    reminders.clone(),
                );
                app.manage(teams.clone());
                {
                    let teams = teams.clone();
                    let rx = rx.clone();
                    tauri::async_runtime::spawn(async move {
                        teams.reconcile().await;
                        teams.spawn_watch(rx);
                    });
                }
                let watch = memory::MemoryWatch { rx, history };
                app.manage(watch.clone());
                control::spawn_server(
                    name,
                    Arc::new(control::handler::AppControl {
                        reminders: reminders.clone(),
                        memory: Some(watch),
                        gate: Some(gate),
                        queue: Some(queue),
                        studio: Some(studio),
                        caller_lookup: Some({
                            let teams = teams.clone();
                            Arc::new(move |h: &gate::lease::LeaseHolder| teams.caller(h))
                        }),
                        teams: Some(teams),
                        favorites: Some({
                            let handle = handle.clone();
                            let dir = data_dir.clone();
                            Arc::new(move |path: &str| favorites::mark_done_via(&dir, path, |fav| {
                                use tauri::Emitter;
                                handle
                                    .emit("favorite-done", json!({ "session": fav.session, "workspaceId": fav.workspace_id }))
                                    .map_err(|e| e.to_string())
                            }))
                        }),
                    }),
                );
                reminders.spawn();
            }
            app::tray::init(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                if let Some(ui) = window.try_state::<Arc<memory::UiActivity>>() {
                    ui.set_visible(false);
                }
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
            commands::install_herdr,
            commands::load_persisted,
            commands::save_persisted,
            commands::app_restart,
            commands::set_smooth_scroll,
            commands::autostart_get,
            commands::autostart_set,
            commands::tray_render_mode,
            commands::attach,
            commands::detach,
            commands::create_session,
            commands::stop_session,
            commands::pty_write,
            crate::app::clipboard::clipboard_paste_snapshot,
            commands::pty_resize,
            commands::herdr_call,
            commands::set_active_session,
            commands::git_branch,
            commands::git_dirty,
            commands::watch_heads,
            commands::open_path,
            commands::reveal_path,
            commands::complete_dirs,
            commands::fs_list_dir,
            commands::fs_git_status,
            commands::fs_read,
            commands::fs_write,
            commands::prettier_available,
            commands::prettier_format,
            commands::fs_meta,
            commands::fs_list_files,
            commands::table_open,
            commands::table_close,
            commands::table_page,
            commands::table_cell,
            commands::table_search,
            commands::table_copy,
            commands::table_origin_rows,
            commands::fs_watch_set,
            commands::fs_watch_clear,
            commands::fs_stat,
            commands::fs_open_external,
            commands::fs_open_default,
            commands::fs_reveal,
            commands::reminders_list,
            commands::reminder_add,
            commands::reminder_cancel,
            commands::reminder_snooze,
            commands::reminder_complete,
            commands::reminder_reschedule,
            commands::memory_status,
            commands::inbox_list,
            commands::inbox_mark_read,
            commands::inbox_mark_unread,
            commands::inbox_delete,
            commands::inbox_clear,
            commands::limit_answer,
            commands::limits_get,
            commands::gate_usage,
            commands::limits_set,
            commands::queue_list,
            commands::queue_add,
            commands::queue_cancel,
            commands::queue_pause,
            commands::ui_state,
            commands::mcp_agents_detect,
            commands::mcp_agents_apply,
            commands::team_settings_get,
            commands::team_settings_save,
            commands::studio_check,
            commands::teams_list,
            commands::team_create,
            commands::team_close,
            commands::team_set_mode,
            commands::team_pause,
            commands::team_resume,
            commands::team_auto_check,
            commands::approvals_list,
            commands::approval_decide,
            commands::approval_decide_team,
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
