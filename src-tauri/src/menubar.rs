//! Pip in the menu bar. Reads what Outrein is doing, picks Pip's mood from it
//! and swaps the 18 pt template glyphs (see `brand/pip/menubar.py`) while a
//! mood animates. Calm by default: only Working, Asleep and the one-off Done
//! hop move, and idle Pip blinks once in a while. Reduce Motion and the
//! "Pip, still" icon setting hold every mood on one still frame.

mod glyphs;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Runtime};

/// What the icon says, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    /// Computer use is driving another app.
    Computer,
    /// An approval, plan or changeset review is waiting.
    Needs,
    /// A run failed while the window was in the background.
    Error,
    /// An agent is working.
    Working,
    /// Sleep or Dream is running.
    Asleep,
    /// A run finished while the window was in the background.
    Done,
    /// The Ollama server does not answer.
    Offline,
    Idle,
}

/// The facts the mood is picked from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Signals {
    pub computer: bool,
    pub needs: usize,
    pub error_unseen: bool,
    pub working: usize,
    pub asleep: bool,
    pub done_unseen: bool,
    pub offline: bool,
}

pub fn mood(s: &Signals) -> Mood {
    if s.computer {
        Mood::Computer
    } else if s.needs > 0 {
        Mood::Needs
    } else if s.error_unseen {
        Mood::Error
    } else if s.working > 0 {
        Mood::Working
    } else if s.asleep {
        Mood::Asleep
    } else if s.done_unseen {
        Mood::Done
    } else if s.offline {
        Mood::Offline
    } else {
        Mood::Idle
    }
}

/// The menu bar icon setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Pip,
    Still,
    Brackets,
}

impl Style {
    pub fn parse(s: &str) -> Style {
        match s {
            "still" => Style::Still,
            "brackets" => Style::Brackets,
            _ => Style::Pip,
        }
    }
}

const PECK_MS: u64 = 160;
const HOP_MS: u64 = 240;
const BLINK_EVERY_MS: u64 = 29_000;
const BLINK_MS: u64 = 160;
const Z_MS: u64 = 1_000;

/// The glyph to show `t` ms after the mood began. `still` holds one frame.
pub fn frame(m: Mood, t: u64, still: bool) -> &'static str {
    match m {
        Mood::Computer => "computer",
        Mood::Needs => "needs",
        Mood::Error => "error",
        Mood::Offline => "offline",
        Mood::Working if still => "working-0",
        Mood::Working => {
            ["working-0", "working-1", "working-2", "working-3"][(t / PECK_MS % 4) as usize]
        }
        Mood::Asleep if still => "sleep-0",
        Mood::Asleep => ["sleep-0", "sleep-1"][(t / Z_MS % 2) as usize],
        Mood::Done if still || t >= 2 * HOP_MS => "done",
        Mood::Done if t < HOP_MS => "done-0",
        Mood::Done => "done-1",
        // The first blink waits a while, so a fresh idle doesn't wink at once.
        Mood::Idle if !still && t >= BLINK_EVERY_MS && t % BLINK_EVERY_MS < BLINK_MS => "blink",
        Mood::Idle => "idle",
    }
}

/// True while the frame can still change on its own.
fn animates(m: Mood, still: bool) -> bool {
    !still && matches!(m, Mood::Working | Mood::Asleep | Mood::Done | Mood::Idle)
}

/// What the tooltip says.
pub fn describe(s: &Signals, driving: Option<&str>) -> String {
    let n = |k: usize, one: &str, many: &str| {
        if k == 1 {
            format!("1 {one}")
        } else {
            format!("{k} {many}")
        }
    };
    match mood(s) {
        Mood::Computer => format!("Outrein · {}", driving.unwrap_or("Using apps")),
        Mood::Needs => format!(
            "Outrein · {}",
            n(s.needs, "thing needs you", "things need you")
        ),
        Mood::Error => "Outrein · A run went wrong".into(),
        Mood::Working => format!("Outrein · Working on {}", n(s.working, "chat", "chats")),
        Mood::Asleep => "Outrein · Asleep".into(),
        Mood::Done => "Outrein · Done".into(),
        Mood::Offline => "Outrein · Ollama isn't answering".into(),
        Mood::Idle => "Outrein".into(),
    }
}

/// Draws a glyph grid as black-on-clear RGBA at `scale` px per grid cell.
pub fn raster(grid: &str, scale: u32) -> (Vec<u8>, u32, u32) {
    let rows: Vec<&[u8]> = grid.split('/').map(str::as_bytes).collect();
    let h = rows.len() as u32 * scale;
    let w = rows.first().map_or(0, |r| r.len()) as u32 * scale;
    let mut px = vec![0u8; (w * h * 4) as usize];
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            let alpha = match c {
                b'#' => 255,
                b'o' => 89,
                _ => continue,
            };
            for dy in 0..scale {
                for dx in 0..scale {
                    let px_x = x as u32 * scale + dx;
                    let px_y = y as u32 * scale + dy;
                    px[((px_y * w + px_x) * 4 + 3) as usize] = alpha;
                }
            }
        }
    }
    (px, w, h)
}

/// The glyph as a tray image, drawn at 2x so one Pip pixel is 2 px on Retina.
pub fn image(name: &str) -> Option<tauri::image::Image<'static>> {
    let (px, w, h) = raster(glyphs::grid(name)?, 2);
    Some(tauri::image::Image::new_owned(px, w, h))
}

// ---- State the app reports ----

static DONE_UNSEEN: AtomicBool = AtomicBool::new(false);
static ERROR_UNSEEN: AtomicBool = AtomicBool::new(false);
static OFFLINE: AtomicBool = AtomicBool::new(false);
/// Bumped whenever something the menu shows changes, so the loop rebuilds it.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn handle() -> &'static OnceLock<AppHandle> {
    static APP: OnceLock<AppHandle> = OnceLock::new();
    &APP
}

/// Chats that finished while the window was in the background and not yet
/// looked at, newest last. The menu marks them.
pub fn unseen_chats() -> &'static Mutex<Vec<String>> {
    static UNSEEN: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    UNSEEN.get_or_init(Default::default)
}

fn main_window_focused() -> bool {
    handle()
        .get()
        .and_then(|app| app.get_webview_window("main"))
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false)
}

/// An agent run ended. When the window wasn't in front, Pip hops (or winces)
/// and keeps the mark until the menu is opened or the window comes forward.
pub fn run_ended(conversation_id: &str, ok: bool, cancelled: bool) {
    GENERATION.fetch_add(1, Ordering::Relaxed);
    if cancelled || main_window_focused() {
        return;
    }
    if ok {
        DONE_UNSEEN.store(true, Ordering::Relaxed);
    } else {
        ERROR_UNSEEN.store(true, Ordering::Relaxed);
    }
    let mut unseen = unseen_chats().lock().unwrap();
    unseen.retain(|c| c != conversation_id);
    unseen.push(conversation_id.to_string());
    let excess = unseen.len().saturating_sub(5);
    unseen.drain(..excess);
}

/// The person looked: the menu opened or the window came forward.
pub fn seen() {
    let had =
        DONE_UNSEEN.swap(false, Ordering::Relaxed) | ERROR_UNSEEN.swap(false, Ordering::Relaxed);
    if had {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Clears a chat's mark once it is opened.
pub fn opened(conversation_id: &str) {
    unseen_chats()
        .lock()
        .unwrap()
        .retain(|c| c != conversation_id);
}

/// Asks the loop to rebuild the menu soon.
pub fn changed() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

fn signals<R: Runtime>(app: &AppHandle<R>) -> Signals {
    let mut s = Signals {
        computer: crate::computer::driving_label().is_some(),
        error_unseen: ERROR_UNSEEN.load(Ordering::Relaxed),
        asleep: crate::night::status().state != "awake",
        done_unseen: DONE_UNSEEN.load(Ordering::Relaxed),
        offline: OFFLINE.load(Ordering::Relaxed),
        ..Default::default()
    };
    if let Some(state) = app.try_state::<crate::AppState>() {
        s.needs = state.pending.lock().unwrap().len()
            + state.reviews.lock().unwrap().len()
            + state.plans.lock().unwrap().len();
        s.working = state
            .running
            .lock()
            .unwrap()
            .keys()
            .filter(|k| k.as_str() != crate::RECALL_KEY)
            .count();
    }
    s.working = s
        .working
        .max(crate::quickask::running_chats().lock().unwrap().len());
    s
}

/// The menu's status line: what Pip is doing, in a few words.
pub fn summary<R: Runtime>(app: &AppHandle<R>) -> String {
    let s = signals(app);
    let mut parts = Vec::new();
    if let Some(using) = crate::computer::driving_label() {
        parts.push(using);
    }
    if s.needs > 0 {
        parts.push(format!("{} waiting for you", s.needs));
    }
    if s.working > 0 {
        parts.push(format!("{} working", s.working));
    }
    if s.asleep {
        parts.push("Asleep".into());
    }
    if s.offline {
        parts.push("Ollama isn't answering".into());
    }
    if parts.is_empty() {
        "All quiet".into()
    } else {
        parts.join(" · ")
    }
}

#[cfg(target_os = "macos")]
fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(not(target_os = "macos"))]
fn reduce_motion() -> bool {
    false
}

/// Starts the loop that keeps the icon, tooltip and menu in step.
pub fn start(app: AppHandle) {
    let _ = handle().set(app.clone());
    let probe = app.clone();
    tauri::async_runtime::spawn(async move { watch_server(probe).await });
    std::thread::spawn(move || run(app));
}

fn run(app: AppHandle) {
    let mut last_mood = None;
    let mut since = Instant::now();
    let mut shown: Option<(&'static str, Style)> = None;
    let mut tip = String::new();
    let mut built = GENERATION.load(Ordering::Relaxed);
    let mut last_build = Instant::now();
    let mut motion_checked: Option<(Instant, bool)> = None;
    loop {
        let s = signals(&app);
        let m = mood(&s);
        if last_mood != Some(m) {
            last_mood = Some(m);
            since = Instant::now();
            changed();
        }
        let style = crate::quickask::current_style();
        let reduce = match motion_checked {
            Some((at, v)) if at.elapsed() < Duration::from_secs(5) => v,
            _ => {
                let v = reduce_motion();
                motion_checked = Some((Instant::now(), v));
                v
            }
        };
        let still = style != Style::Pip || reduce;
        let name = frame(m, since.elapsed().as_millis() as u64, still);
        if let Some(tray) = app.tray_by_id(crate::quickask::TRAY) {
            if shown != Some((name, style)) {
                let img = if style == Style::Brackets {
                    Some(crate::quickask::tray_image())
                } else {
                    image(name)
                };
                if tray.set_icon(img).is_ok() {
                    let _ = tray.set_icon_as_template(true);
                    shown = Some((name, style));
                }
            }
            let words = describe(&s, crate::computer::driving_label().as_deref());
            if words != tip {
                let _ = tray.set_tooltip(Some(&words));
                tip = words;
            }
            // Rebuild the menu when something it shows changed, and once a
            // minute so "18 min ago" stays true.
            let generation = GENERATION.load(Ordering::Relaxed);
            if generation != built || last_build.elapsed() > Duration::from_secs(60) {
                built = generation;
                last_build = Instant::now();
                crate::quickask::rebuild_tray(&app);
            }
        } else {
            shown = None;
        }
        std::thread::sleep(if animates(m, still) {
            Duration::from_millis(80)
        } else {
            Duration::from_millis(400)
        });
    }
}

/// Checks once a minute whether the enabled Ollama server answers.
async fn watch_server(app: AppHandle) {
    loop {
        let (base, http) = {
            let state = app.state::<crate::AppState>();
            (crate::ollama_base(&state), state.http.clone())
        };
        let offline = match base {
            Some(base) => http
                .get(format!("{}/api/version", base.trim_end_matches('/')))
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .map(|r| !r.status().is_success())
                .unwrap_or(true),
            None => false,
        };
        if OFFLINE.swap(offline, Ordering::Relaxed) != offline {
            changed();
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mood_follows_priority() {
        let mut s = Signals::default();
        assert_eq!(mood(&s), Mood::Idle);
        s.offline = true;
        assert_eq!(mood(&s), Mood::Offline);
        s.done_unseen = true;
        assert_eq!(mood(&s), Mood::Done);
        s.asleep = true;
        assert_eq!(mood(&s), Mood::Asleep);
        s.working = 2;
        assert_eq!(mood(&s), Mood::Working);
        s.error_unseen = true;
        assert_eq!(mood(&s), Mood::Error);
        s.needs = 1;
        assert_eq!(mood(&s), Mood::Needs);
        s.computer = true;
        assert_eq!(mood(&s), Mood::Computer);
    }

    #[test]
    fn frames_animate_only_when_moving() {
        assert_eq!(frame(Mood::Working, 0, false), "working-0");
        assert_eq!(frame(Mood::Working, PECK_MS, false), "working-1");
        assert_eq!(frame(Mood::Working, PECK_MS * 5, true), "working-0");
        assert_eq!(frame(Mood::Done, 0, false), "done-0");
        assert_eq!(frame(Mood::Done, HOP_MS, false), "done-1");
        assert_eq!(frame(Mood::Done, 10_000, false), "done");
        assert_eq!(frame(Mood::Done, 0, true), "done");
        assert_eq!(frame(Mood::Idle, 0, false), "idle");
        assert_eq!(frame(Mood::Idle, BLINK_EVERY_MS, false), "blink");
        assert_eq!(frame(Mood::Idle, BLINK_EVERY_MS, true), "idle");
        assert_eq!(frame(Mood::Asleep, Z_MS, false), "sleep-1");
        assert!(!animates(Mood::Needs, false));
        assert!(!animates(Mood::Working, true));
    }

    #[test]
    fn every_frame_has_a_grid_of_18_rows() {
        let names = [
            "idle",
            "blink",
            "working-0",
            "working-1",
            "working-2",
            "working-3",
            "needs",
            "done-0",
            "done-1",
            "done",
            "error",
            "sleep-0",
            "sleep-1",
            "offline",
            "computer",
        ];
        for m in [
            Mood::Computer,
            Mood::Needs,
            Mood::Error,
            Mood::Working,
            Mood::Asleep,
            Mood::Done,
            Mood::Offline,
            Mood::Idle,
        ] {
            for t in [0, PECK_MS, HOP_MS, Z_MS, BLINK_EVERY_MS] {
                assert!(names.contains(&frame(m, t, false)));
            }
        }
        for n in names {
            let g = glyphs::grid(n).unwrap();
            let rows: Vec<&str> = g.split('/').collect();
            assert_eq!(rows.len(), 18, "{n}");
            assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{n}");
            let (px, w, h) = raster(g, 2);
            assert_eq!((h, px.len() as u32), (36, w * h * 4));
            assert!(px.iter().skip(3).step_by(4).any(|&a| a == 255) || n == "offline");
        }
    }

    #[test]
    fn tooltip_counts() {
        let s = Signals {
            working: 2,
            ..Default::default()
        };
        assert_eq!(describe(&s, None), "Outrein · Working on 2 chats");
        let s = Signals {
            needs: 1,
            ..Default::default()
        };
        assert_eq!(describe(&s, None), "Outrein · 1 thing needs you");
        assert_eq!(describe(&Signals::default(), None), "Outrein");
    }

    #[test]
    fn style_parses_with_pip_default() {
        assert_eq!(Style::parse("still"), Style::Still);
        assert_eq!(Style::parse("brackets"), Style::Brackets);
        assert_eq!(Style::parse(""), Style::Pip);
    }
}
