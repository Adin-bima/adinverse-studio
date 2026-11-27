//! Keeps the main webview on the app's own pages. Links in terminal output are untrusted, so no
//! navigation or `window.open` may carry a `file://` (or any other) URI out to the OS.

use super::MAIN_WINDOW;
use tauri::webview::{NewWindowResponse, WebviewWindowBuilder};
use tauri::Url;

/// True for the app's own pages: `tauri://localhost`; on Windows `http://tauri.localhost`, or
/// `https://` when the window sets `useHttpsScheme` (`https`); no explicit port on either;
/// `about:blank`; and in dev builds the dev server's origin.
pub fn is_app_url(url: &Url, https: bool, dev_url: Option<&Url>) -> bool {
    let app_scheme = if https { "https" } else { "http" };
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost") && url.port().is_none(),
        "about" => url.path() == "blank",
        s if s == app_scheme && url.host_str() == Some("tauri.localhost") && url.port().is_none() => true,
        _ => dev_url.is_some_and(|d| {
            d.scheme() == url.scheme()
                && d.host_str() == url.host_str()
                && d.port_or_known_default() == url.port_or_known_default()
        }),
    }
}

/// Builds the main window (`"create": false` in the config) with the navigation guard and every
/// new-window request denied.
pub fn build_main_window(app: &tauri::App) -> tauri::Result<()> {
    let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == MAIN_WINDOW).cloned() else {
        return Ok(());
    };
    let dev_url = if tauri::is_dev() { app.config().build.dev_url.clone() } else { None };
    let https = cfg.use_https_scheme;
    WebviewWindowBuilder::from_config(app.handle(), &cfg)?
        .on_navigation(move |url| {
            let ok = is_app_url(url, https, dev_url.as_ref());
            if !ok {
                eprintln!("navigation blocked: {} URL", url.scheme());
            }
            ok
        })
        .on_new_window(|url, _| {
            eprintln!("new window blocked: {} URL", url.scheme());
            NewWindowResponse::Deny
        })
        .build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn app_pages_are_allowed() {
        assert!(is_app_url(&u("tauri://localhost/index.html"), false, None));
        assert!(is_app_url(&u("http://tauri.localhost/#x"), false, None));
        assert!(is_app_url(&u("https://tauri.localhost/"), true, None));
        assert!(is_app_url(&u("about:blank"), false, None));
        let dev = u("http://localhost:1420/");
        assert!(is_app_url(&u("http://localhost:1420/src/main.ts"), false, Some(&dev)));
    }

    #[test]
    fn scheme_and_port_must_match_the_app() {
        assert!(!is_app_url(&u("https://tauri.localhost/"), false, None));
        assert!(!is_app_url(&u("http://tauri.localhost/"), true, None));
        assert!(!is_app_url(&u("http://tauri.localhost:8080/"), false, None));
        assert!(!is_app_url(&u("tauri://localhost:9/"), false, None));
    }

    #[test]
    fn everything_else_is_refused() {
        let dev = u("http://localhost:1420/");
        for s in [
            "file:///home/u/a.md",
            "file://localhost/etc/passwd",
            "https://example.com/",
            "http://localhost:1421/",
            "http://localhost:1420/",
            "tauri://evil/",
            "about:srcdoc",
            "smb://host/share",
            "javascript:alert(1)",
        ] {
            let dev_ok = s == "http://localhost:1420/";
            assert_eq!(is_app_url(&u(s), false, Some(&dev)), dev_ok, "{s}");
            assert!(!is_app_url(&u(s), false, None), "{s}");
            assert!(!is_app_url(&u(s), true, None), "{s}");
        }
    }
}
