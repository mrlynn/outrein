//! Pip's own seat in a call: a browser window that belongs to Pip, opened at
//! the call's link. The person presses Join in it once, under Pip's name, and
//! Pip hears the call from there, whether or not the person stays.
//!
//! Nothing here presses buttons in a meeting. Zoom and Google turn automated
//! guests away, and dressing one up as a person isn't something Pip does.
//!
//! The window has a profile of its own in Outrein's data folder, so it can't
//! see the person's tabs or sign-ins, and it never gets a microphone or camera.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::Url;

/// What Pip is called in the list of people. It says what it is there for.
pub const NAME: &str = "Pip (notetaker)";

/// A link to a call Pip can take a seat in.
#[derive(Debug, Clone, PartialEq)]
pub struct Invite {
    /// "Google Meet", "Zoom" or "Teams".
    pub service: &'static str,
    /// Where the window opens, which for Zoom is its page for browsers.
    pub url: String,
}

/// `host` is this domain or below it; `zoom.us.example.com` is not.
fn on(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

impl Invite {
    pub fn read(link: &str) -> Result<Self, String> {
        const NOT_ONE: &str = "That isn't a Google Meet, Zoom or Teams link Pip knows.";
        let url = Url::parse(link.trim()).map_err(|_| NOT_ONE)?;
        let host = url.host_str().unwrap_or_default().to_string();
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            return Err(NOT_ONE.into());
        }
        let path: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
        if host == "meet.google.com" {
            let code = path.first().filter(|c| is_meet_code(c)).ok_or(NOT_ONE)?;
            return Ok(Invite {
                service: "Google Meet",
                url: format!("https://meet.google.com/{code}"),
            });
        }
        if on(&host, "zoom.us") || on(&host, "zoomgov.com") {
            // /j/ is an invitation, /w/ a webinar, /wc/ the page for browsers.
            let id = match path.as_slice() {
                ["j" | "w", id, ..] | ["wc", "join", id, ..] | ["wc", id, ..] => *id,
                _ => return Err(NOT_ONE.into()),
            };
            if !(9..=11).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
                return Err(NOT_ONE.into());
            }
            // The plain link asks to open the Zoom app, where Pip has no seat.
            // Only the passcode comes along: the rest can be the person's own.
            let home = if on(&host, "zoomgov.com") {
                "www.zoomgov.com"
            } else {
                "app.zoom.us"
            };
            let mut join =
                Url::parse(&format!("https://{home}/wc/{id}/join")).map_err(|_| NOT_ONE)?;
            if let Some((_, pwd)) = url.query_pairs().find(|(k, _)| k == "pwd") {
                join.query_pairs_mut().append_pair("pwd", &pwd);
            }
            return Ok(Invite {
                service: "Zoom",
                url: join.into(),
            });
        }
        let teams = host == "teams.microsoft.com" || host == "teams.live.com";
        if teams
            && matches!(
                path.as_slice(),
                ["l", "meetup-join", _, ..] | ["meet", _, ..]
            )
        {
            return Ok(Invite {
                service: "Teams",
                url: url.into(),
            });
        }
        Err(NOT_ONE.into())
    }
}

/// `abc-defg-hij`.
fn is_meet_code(code: &str) -> bool {
    let parts: Vec<&str> = code.split('-').collect();
    parts.iter().map(|p| p.len()).eq([3, 4, 3])
        && parts
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// Browsers Pip can use. All are Chrome underneath: they take a profile of
/// their own, and the three services work in them.
const BROWSERS: &[(&str, &str)] = &[
    ("Google Chrome.app", "Google Chrome"),
    ("Microsoft Edge.app", "Microsoft Edge"),
    ("Brave Browser.app", "Brave Browser"),
    ("Chromium.app", "Chromium"),
];

fn browser_in(folders: &[PathBuf]) -> Option<PathBuf> {
    BROWSERS
        .iter()
        .flat_map(|(app, program)| {
            folders
                .iter()
                .map(move |f| f.join(app).join("Contents/MacOS").join(program))
        })
        .find(|p| p.is_file())
}

fn browser() -> Option<PathBuf> {
    let mut folders = vec![PathBuf::from("/Applications")];
    folders.extend(dirs::home_dir().map(|h| h.join("Applications")));
    browser_in(&folders)
}

/// The window's process, for quitting the app without waiting for a call.
static OPEN: Mutex<Option<u32>> = Mutex::new(None);

fn ask_to_quit(pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: a signal to one process, no memory involved.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
}

/// Closes the window at once, for when the app quits.
pub fn stop_now() {
    if let Some(pid) = OPEN.lock().unwrap().take() {
        ask_to_quit(pid);
    }
}

/// Pip's window. Closing it is how Pip leaves the call, so it is closed when
/// this is dropped.
pub struct Seat {
    child: Child,
}

impl Seat {
    pub fn open(invite: &Invite, data_dir: &Path) -> Result<Self, String> {
        let program = browser().ok_or(
            "Pip needs Google Chrome, Microsoft Edge or Brave on this Mac to join a call.",
        )?;
        Self::open_with(&program, &invite.url, &data_dir.join("seat"), &[])
    }

    fn open_with(program: &Path, url: &str, home: &Path, more: &[&str]) -> Result<Self, String> {
        let failed = |e: std::io::Error| format!("Pip's window didn't open: {e}");
        close_leftover(home);
        prepare(home).map_err(failed)?;
        let mut data = std::ffi::OsString::from("--user-data-dir=");
        data.push(home);
        let child = Command::new(program)
            .arg(data)
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--window-size=1000,720",
                // The window is usually behind others, and has to go on hearing.
                "--disable-backgrounding-occluded-windows",
                "--disable-renderer-backgrounding",
            ])
            .args(more)
            .arg(format!("--app={url}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        *OPEN.lock().unwrap() = Some(child.id());
        Ok(Seat { child })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The person quit it.
    pub fn closed(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut open = OPEN.lock().unwrap();
        if *open == Some(self.child.id()) {
            *open = None;
        }
        drop(open);
        if self.closed() {
            return;
        }
        // Asked first, so it leaves the call and saves its profile.
        ask_to_quit(self.child.id());
        let began = Instant::now();
        while !self.closed() && began.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !self.closed() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Closes a window that outlived a crash of Outrein. While it has the profile,
/// a new one would hand its link over and quit.
fn close_leftover(home: &Path) {
    // Chrome's lock is a link to "computer-pid".
    let Some(pid) = std::fs::read_link(home.join("SingletonLock"))
        .ok()
        .and_then(|l| l.to_string_lossy().rsplit('-').next()?.parse::<u32>().ok())
    else {
        return;
    };
    // The number may have gone to another program since.
    let ours = || {
        Command::new("ps")
            .args(["-ww", "-o", "command=", "-p", &pid.to_string()])
            .output()
            .is_ok_and(|o| {
                String::from_utf8_lossy(&o.stdout).contains(home.to_string_lossy().as_ref())
            })
    };
    let began = Instant::now();
    while ours() && began.elapsed() < Duration::from_secs(3) {
        ask_to_quit(pid);
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Makes the profile, and sees to it that no page in it is ever given a
/// microphone, a camera or the right to notify.
fn prepare(home: &Path) -> std::io::Result<()> {
    let folder = home.join("Default");
    std::fs::create_dir_all(&folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // It holds Pip's sign-in, if the person gave it one.
        std::fs::set_permissions(home, std::fs::Permissions::from_mode(0o700))?;
    }
    let file = folder.join("Preferences");
    let mut all: serde_json::Value = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    for what in ["media_stream_mic", "media_stream_camera", "notifications"] {
        // 2 is "block".
        put(
            &mut all,
            &["profile", "default_content_setting_values", what],
            2.into(),
        );
    }
    std::fs::write(file, all.to_string())
}

/// Sets one value deep in an object, making the way there.
fn put(at: &mut serde_json::Value, path: &[&str], value: serde_json::Value) {
    let mut at = at;
    for key in path {
        if !at.is_object() {
            *at = serde_json::json!({});
        }
        at = &mut at[*key];
    }
    *at = value;
}

/// Knows when there is nothing left to sit in on. The person may be gone, so
/// nobody else would notice.
pub struct Patience {
    opened: Instant,
    last_words: Option<Instant>,
}

impl Patience {
    /// Hosts are late, and waiting rooms are slow.
    const FOR_THE_START: Duration = Duration::from_secs(60 * 60);
    /// Longer than a coffee break.
    const FOR_MORE: Duration = Duration::from_secs(20 * 60);

    pub fn new(now: Instant) -> Self {
        Self {
            opened: now,
            last_words: None,
        }
    }

    pub fn heard(&mut self, now: Instant) {
        self.last_words = Some(now);
    }

    pub fn over(&self, now: Instant) -> bool {
        match self.last_words {
            Some(t) => now.saturating_duration_since(t) >= Self::FOR_MORE,
            None => now.saturating_duration_since(self.opened) >= Self::FOR_THE_START,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("outrein-seat-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_links_to_calls_and_keeps_only_what_joining_needs() {
        let read = |l: &str| Invite::read(l).map(|i| (i.service, i.url));
        assert_eq!(
            read(" https://meet.google.com/abc-defg-hij?authuser=1 ").unwrap(),
            ("Google Meet", "https://meet.google.com/abc-defg-hij".into())
        );
        assert_eq!(
            read("https://us02web.zoom.us/j/96000000084?pwd=aB3.1&uname=Me&zak=secret").unwrap(),
            (
                "Zoom",
                "https://app.zoom.us/wc/96000000084/join?pwd=aB3.1".into()
            )
        );
        for link in [
            "https://app.zoom.us/wc/96000000084/join",
            "https://zoom.us/wc/join/96000000084",
        ] {
            assert_eq!(
                read(link).unwrap().1,
                "https://app.zoom.us/wc/96000000084/join"
            );
        }
        for link in [
            "https://teams.microsoft.com/l/meetup-join/19%3ameeting_x/0?context=y",
            "https://teams.live.com/meet/9312345678?p=abc",
        ] {
            assert_eq!(read(link).unwrap(), ("Teams", link.into()));
        }
        for link in [
            "",
            "zoom",
            "http://meet.google.com/abc-defg-hij",
            "https://meet.google.com/landing",
            "https://meet.google.com.example.com/abc-defg-hij",
            "https://notzoom.us/j/96000000084",
            "https://zoom.us/profile",
            "https://zoom.us/j/12",
            "https://me@zoom.us/j/96000000084",
            "https://teams.microsoft.com/",
            "https://example.com/?u=https://zoom.us/j/96000000084",
        ] {
            assert!(read(link).is_err(), "{link}");
        }
    }

    #[test]
    fn finds_a_browser_that_is_here() {
        let f = Folder::new();
        let apps = std::slice::from_ref(&f.0);
        assert_eq!(browser_in(apps), None);
        let program = f.0.join("Brave Browser.app/Contents/MacOS/Brave Browser");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "").unwrap();
        assert_eq!(browser_in(apps), Some(program));
    }

    #[test]
    fn the_profile_never_gets_a_microphone_and_keeps_the_rest() {
        let f = Folder::new();
        let file = f.0.join("Default/Preferences");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            r#"{"account":"pip","profile":{"name":"Pip","default_content_setting_values":{"media_stream_mic":1}}}"#,
        )
        .unwrap();
        prepare(&f.0).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(v["account"], "pip");
        assert_eq!(v["profile"]["name"], "Pip");
        let set = &v["profile"]["default_content_setting_values"];
        assert_eq!(set["media_stream_mic"], 2);
        assert_eq!(set["media_stream_camera"], 2);
        std::fs::write(&file, "not json").unwrap();
        prepare(&f.0).unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("media_stream_mic")
        );
    }

    #[cfg(unix)]
    #[test]
    fn leaving_closes_the_window() {
        use std::os::unix::fs::PermissionsExt;
        let f = Folder::new();
        let program = f.0.join("browser");
        std::fs::write(
            &program,
            "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/args\"\nexec sleep 60\n",
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut seat = Seat::open_with(
            &program,
            "https://meet.google.com/abc-defg-hij",
            &f.0.join("p"),
            &[],
        )
        .unwrap();
        let began = Instant::now();
        let args = loop {
            let a = std::fs::read_to_string(f.0.join("args")).unwrap_or_default();
            if a.ends_with('\n') || began.elapsed() > Duration::from_secs(10) {
                break a;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(args.contains("--user-data-dir="), "{args}");
        assert!(args.contains("--app=https://meet.google.com/abc-defg-hij"));
        assert!(!seat.closed());
        let pid = i32::try_from(seat.pid()).unwrap();
        drop(seat);
        // SAFETY: signal 0 only asks whether the process is there.
        assert_ne!(unsafe { libc::kill(pid, 0) }, 0);
    }

    #[test]
    fn waits_for_a_late_host_and_leaves_an_empty_room() {
        let t = Instant::now();
        let min = |m: u64| t + Duration::from_secs(m * 60);
        let mut p = Patience::new(t);
        assert!(!p.over(min(59)));
        assert!(p.over(min(60)));
        p.heard(min(61));
        assert!(!p.over(min(80)));
        assert!(p.over(min(81)));
    }
}
