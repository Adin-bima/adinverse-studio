//! WebKitGTK animates wheel scrolling by default, which reads as input lag in the file viewer.

use tauri::AppHandle;

/// Sets `enable-smooth-scrolling` on the main webview; does nothing off Linux.
pub fn apply(app: &AppHandle, enabled: bool) {
    #[cfg(target_os = "linux")]
    {
        use tauri::Manager;
        use webkit2gtk::{SettingsExt, WebViewExt};
        let Some(win) = app.get_webview_window(super::MAIN_WINDOW) else { return };
        let _ = win.with_webview(move |wv| {
            if let Some(settings) = wv.inner().settings() {
                settings.set_enable_smooth_scrolling(enabled);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (app, enabled);
}
