//! The "agent is driving" frame: a transparent, click-through window drawn
//! around the app's window, with a label saying how to stop.

use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

use super::Driven;

pub const LABEL: &str = "computer-overlay";
/// Space around the app's window for the border.
const MARGIN: f64 = 8.0;
/// Room below the window for the label.
const LABEL_HEIGHT: f64 = 40.0;

/// The overlay's frame for a window frame: a margin all round and the label below.
pub fn frame_for(window: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (x, y, w, h) = window;
    (
        x - MARGIN,
        y - MARGIN,
        w + 2.0 * MARGIN,
        h + 2.0 * MARGIN + LABEL_HEIGHT,
    )
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Shows the frame around `d`, or moves it there.
pub fn show(app: Option<&AppHandle>, d: &Driven) {
    let Some(app) = app.cloned() else {
        return;
    };
    let d = d.clone();
    std::thread::spawn(move || {
        let (x, y, w, h) = frame_for(d.frame);
        let name = serde_json::to_string(&d.app).unwrap_or_else(|_| "\"\"".into());
        if let Some(win) = app.get_webview_window(LABEL) {
            let _ = win.set_position(LogicalPosition::new(x, y));
            let _ = win.set_size(LogicalSize::new(w, h));
            let _ = win.eval(format!("window.__ohOverlay && window.__ohOverlay({name})"));
            let _ = win.show();
            return;
        }
        let url = format!("index.html?overlay=1&app={}", encode(&d.app));
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App(url.into()))
            .title("OpenHarness is using an app")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .visible_on_all_workspaces(true)
            .position(x, y)
            .inner_size(w, h)
            .build();
        match built {
            Ok(win) => {
                let _ = win.set_ignore_cursor_events(true);
            }
            Err(e) => eprintln!("computer use overlay: {e}"),
        }
    });
}

pub fn hide(app: Option<&AppHandle>) {
    let Some(app) = app.cloned() else {
        return;
    };
    std::thread::spawn(move || {
        if let Some(win) = app.get_webview_window(LABEL) {
            let _ = win.hide();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_leaves_room_for_border_and_label() {
        assert_eq!(
            frame_for((100.0, 200.0, 300.0, 400.0)),
            (92.0, 192.0, 316.0, 456.0)
        );
        assert_eq!(encode("Microsoft Word"), "Microsoft%20Word");
    }
}
