//! Keeps the app's own window on the app. A link to anything else, such as a
//! dev server the agent started on localhost:3002, opens in the person's
//! default browser instead of replacing the OpenHarness window.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};
use tauri_plugin_opener::OpenerExt;

/// Port of `devUrl` in tauri.conf.json.
const DEV_PORT: u16 = 1420;

/// True when the URL is the app itself: the bundled frontend, or the Vite
/// dev server in debug builds.
pub fn is_app_url(url: &Url, dev: bool) -> bool {
    match url.scheme() {
        "tauri" | "asset" | "ipc" | "about" | "data" | "blob" => true,
        "http" | "https" => {
            let host = url.host_str().unwrap_or("");
            if host == "tauri.localhost" || host == "ipc.localhost" || host == "asset.localhost" {
                return true;
            }
            dev && matches!(host, "localhost" | "127.0.0.1")
                && url.port_or_known_default() == Some(DEV_PORT)
        }
        _ => false,
    }
}

/// True when the URL should be handed to the system instead.
pub fn is_external(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto" | "tel")
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("external-links")
        .on_navigation(|webview, url| {
            if is_app_url(url, cfg!(debug_assertions)) {
                return true;
            }
            if is_external(url)
                && let Err(e) = webview
                    .app_handle()
                    .opener()
                    .open_url(url.as_str(), None::<&str>)
            {
                eprintln!("could not open {url}: {e}");
            }
            false
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn app_urls_stay() {
        assert!(is_app_url(&u("tauri://localhost/index.html"), false));
        assert!(is_app_url(&u("http://tauri.localhost/"), false));
        assert!(is_app_url(&u("http://localhost:1420/#x"), true));
        assert!(is_app_url(&u("about:blank"), false));
    }

    #[test]
    fn other_urls_leave() {
        assert!(!is_app_url(&u("http://localhost:3002/"), true));
        assert!(!is_app_url(&u("http://localhost:1420/"), false));
        assert!(!is_app_url(&u("https://example.com/"), true));
        assert!(!is_app_url(&u("file:///etc/hosts"), true));
        assert!(is_external(&u("http://localhost:3002/")));
        assert!(is_external(&u("mailto:a@b.c")));
        assert!(!is_external(&u("file:///etc/hosts")));
    }
}
