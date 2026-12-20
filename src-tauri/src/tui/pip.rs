//! Pip's existing 4×8 pixel atlas, rendered without a new asset or sidecar.
//! Animation rows/timing mirror src/art/pip/pip.css. Rendering never reads stdin:
//! auto mode conservatively identifies known terminals, with explicit overrides.
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::ValueEnum;
use crossterm::{
    cursor::{MoveTo, RestorePosition, SavePosition},
    queue,
    style::Print,
};
use std::{
    io::{self, Cursor, Write},
    time::{Duration, Instant},
};

const SHEET: &[u8] = include_bytes!("../../../src/art/pip/pip.png");
const FRAME_COUNT: usize = 32; // all eight native animation rows; four columns each
pub(super) const WIDTH: u16 = 8;
pub(super) const HEIGHT: u16 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(super) enum Mode {
    #[default]
    Auto,
    Text,
    Kitty,
    Iterm,
    Off,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum State {
    #[default]
    Idle,
    Listening,
    Thinking,
    Working,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Listening => "listening",
            Self::Thinking => "thinking",
            Self::Working => "working",
        }
    }
    pub(super) fn row(self) -> usize {
        match self {
            Self::Idle => 0,
            Self::Listening => 1,
            Self::Thinking => 2,
            Self::Working => 3,
        }
    }
    pub(super) fn column(self, elapsed: Duration, still: bool) -> usize {
        if still {
            return 0;
        }
        let ms = elapsed.as_millis();
        match self {
            Self::Idle => {
                if ms % 4400 >= 4224 {
                    3
                } else {
                    0
                }
            }
            Self::Listening => (ms % 1400 / 350) as usize,
            Self::Thinking => (ms % 1600 / 400) as usize,
            Self::Working => (ms % 640 / 160) as usize,
        }
    }
}

fn detect(mode: Mode, env: impl Fn(&str) -> Option<String>) -> Mode {
    if mode != Mode::Auto {
        return mode;
    }
    // Multiplexer passthrough and remote feature negotiation are deliberately
    // not guessed. Users can opt in after configuring their terminal.
    if env("TMUX").is_some() || env("STY").is_some() || env("TERM").as_deref() == Some("dumb") {
        return Mode::Text;
    }
    let term = env("TERM").unwrap_or_default();
    match env("TERM_PROGRAM").as_deref() {
        Some("iTerm.app") => Mode::Iterm,
        Some("ghostty") => Mode::Kitty,
        _ if term == "xterm-kitty" || env("KITTY_WINDOW_ID").is_some() => Mode::Kitty,
        _ => Mode::Text,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Cleanup {
    mode: Mode,
    base: u32,
}
impl Cleanup {
    pub fn write(self, out: &mut impl Write) -> io::Result<()> {
        if self.mode == Mode::Kitty {
            for frame in 0..FRAME_COUNT as u32 {
                write!(out, "\x1b_Ga=d,d=I,i={},q=2\x1b\\", self.base + frame)?;
            }
        }
        Ok(())
    }
}

pub(super) struct Pip {
    mode: Mode,
    still: bool,
    base: u32,
    frames: Vec<String>,
    uploaded: [bool; FRAME_COUNT],
    motion: super::motion::Motion,
    started: Instant,
    preview_time: Option<Duration>,
    shown: Option<(usize, u16, u16)>,
    layout: Option<(u16, u16, usize)>,
}
impl Pip {
    pub fn new(mode: Mode, still: bool) -> Self {
        let mut mode = detect(mode, |key| std::env::var(key).ok());
        let frames = if matches!(mode, Mode::Kitty | Mode::Iterm) {
            match encode_frames(SHEET) {
                Ok(frames) => frames,
                Err(_) => {
                    mode = Mode::Text;
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        let bytes = *uuid::Uuid::new_v4().as_bytes();
        let base = (u32::from_le_bytes(bytes[..4].try_into().unwrap()) & 0x7fff_ffe0).max(32);
        Self {
            mode,
            still,
            base,
            frames,
            uploaded: [false; FRAME_COUNT],
            motion: super::motion::Motion::default(),
            started: Instant::now(),
            preview_time: None,
            shown: None,
            layout: None,
        }
    }
    pub fn set_timings(&mut self, timings: &super::motion::Timings) {
        self.motion.timings = timings.clone();
    }
    pub fn next_pose(&self, state: State, now: Duration) -> Duration {
        let mut motion = self.motion.clone();
        let first = motion.frame(state, now, false);
        for ms in 1..=11000 {
            let next = now + Duration::from_millis(ms);
            if motion.frame(state, next, false) != first {
                return next;
            }
        }
        now
    }
    pub fn set_preview_time(&mut self, time: Duration) {
        self.preview_time = Some(time);
    }
    pub fn gesture(&mut self, gesture: super::motion::Gesture) {
        if !self.still && self.mode != Mode::Off {
            self.motion.gesture(
                gesture,
                self.preview_time.unwrap_or_else(|| self.started.elapsed()),
            );
        }
    }
    pub fn layout_changed(&mut self, cols: u16, rows: u16, top: usize) -> bool {
        let next = Some((cols, rows, top));
        let changed = self.layout != next;
        self.layout = next;
        changed
    }
    pub fn invalidate_layout(&mut self) {
        self.layout = None;
    }
    pub fn cleanup(&self) -> Cleanup {
        Cleanup {
            mode: self.mode,
            base: self.base,
        }
    }
    pub fn animate(&self) -> bool {
        self.mode != Mode::Off && !self.still
    }
    pub fn still(&self) -> bool {
        self.still
    }
    pub fn height(&self, cols: u16, rows: u16) -> usize {
        if self.mode != Mode::Off && cols >= 32 && rows >= 10 {
            HEIGHT as usize
        } else {
            1
        }
    }
    pub fn caption(&self, state: State) -> String {
        if self.mode == Mode::Off {
            String::new()
        } else {
            format!("Pip · {}", state.label())
        }
    }
    pub fn compact(&self, state: State) -> &'static str {
        if self.mode == Mode::Off {
            ""
        } else {
            match state {
                State::Idle => "(o,o) ",
                State::Listening => "(O,O) ",
                State::Thinking => "(o,O) ",
                State::Working => "(o,o)> ",
            }
        }
    }
    pub fn draw(
        &mut self,
        out: &mut impl Write,
        state: State,
        col: u16,
        row: u16,
        force: bool,
    ) -> io::Result<()> {
        if self.mode == Mode::Off {
            return Ok(());
        }
        let frame = self.motion.frame(
            state,
            self.preview_time.unwrap_or_else(|| self.started.elapsed()),
            self.still,
        );
        if !force && self.shown == Some((frame, col, row)) {
            return Ok(());
        }
        queue!(out, SavePosition)?;
        self.hide(out)?;
        match self.mode {
            Mode::Kitty => {
                queue!(out, MoveTo(col, row))?;
                if !self.uploaded[frame] {
                    transmit_kitty(out, self.base + frame as u32, &self.frames[frame])?;
                    self.uploaded[frame] = true;
                }
                write!(
                    out,
                    "\x1b_Ga=p,i={},p=1,c={WIDTH},r={HEIGHT},C=1,q=2\x1b\\",
                    self.base + frame as u32
                )?;
            }
            Mode::Iterm => {
                for dy in 0..HEIGHT {
                    queue!(out, MoveTo(col, row + dy), Print("        "))?;
                }
                queue!(out, MoveTo(col, row))?;
                // Keep the entire image above the bottom row to avoid scrolling.
                // Save/RestorePosition handles terminals that advance the cursor.
                let payload = &self.frames[frame];
                let size = payload.len() / 4 * 3
                    - payload.bytes().rev().take_while(|b| *b == b'=').count();
                write!(
                    out,
                    "\x1b]1337;File=inline=1;width={WIDTH};height={HEIGHT};preserveAspectRatio=1;name=cGlwLnBuZw==;size={size}:{payload}\x07"
                )?;
            }
            _ => {
                for (dy, line) in ascii_frame(frame).iter().enumerate() {
                    queue!(out, MoveTo(col, row + dy as u16), Print(line))?;
                }
            }
        }
        self.shown = Some((frame, col, row));
        queue!(out, RestorePosition)?;
        Ok(())
    }
    /// Remove only Pip's placement. Retain Kitty's cached pixels for redisplay.
    pub fn hide(&mut self, out: &mut impl Write) -> io::Result<()> {
        if let Some((frame, _, _)) = self.shown.take()
            && self.mode == Mode::Kitty
        {
            write!(
                out,
                "\x1b_Ga=d,d=i,i={},p=1,q=2\x1b\\",
                self.base + frame as u32
            )?;
        }
        Ok(())
    }
}

fn encode_frames(bytes: &[u8]) -> Result<Vec<String>, image::ImageError> {
    let sheet = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?;
    if sheet.width() != 128 || sheet.height() != 256 {
        return Err(image::ImageError::IoError(io::Error::new(
            io::ErrorKind::InvalidData,
            "Pip atlas must be 4×8 frames of 32 pixels",
        )));
    }
    (0..FRAME_COUNT)
        .map(|i| {
            let frame = sheet.crop_imm((i % 4) as u32 * 32, (i / 4) as u32 * 32, 32, 32);
            let mut png = Cursor::new(Vec::new());
            frame.write_to(&mut png, image::ImageFormat::Png)?;
            Ok(STANDARD.encode(png.into_inner()))
        })
        .collect()
}

fn transmit_kitty(out: &mut impl Write, id: u32, payload: &str) -> io::Result<()> {
    let chunks: Vec<_> = payload.as_bytes().chunks(4096).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let more = usize::from(i + 1 < chunks.len());
        if i == 0 {
            write!(out, "\x1b_Ga=t,t=d,f=100,i={id},q=2,m={more};")?;
        } else {
            write!(out, "\x1b_Gq=2,m={more};")?;
        }
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

fn ascii_frame(frame: usize) -> [&'static str; 4] {
    let column = frame % 4;
    match frame / 4 {
        4 => {
            let mut bird = ascii(State::Idle, 0);
            bird[1] = if column == 1 || column == 2 {
                " (^,^)  "
            } else {
                " (o,o)  "
            };
            bird[2] = if column == 1 || column == 2 {
                ascii(State::Working, 1)[2]
            } else {
                ascii(State::Working, 0)[2]
            };
            bird
        }
        7 => ascii(State::Listening, column),
        row => ascii(
            [
                State::Idle,
                State::Listening,
                State::Thinking,
                State::Working,
            ][row.min(3)],
            column,
        ),
    }
}

fn ascii(state: State, frame: usize) -> [&'static str; 4] {
    let face = match (state, frame) {
        (State::Idle, 3) => " (-,-)  ",
        (State::Listening, 1 | 2) => " (O,O)  ",
        (State::Thinking, 1 | 2) => " (o,O)  ",
        _ => " (o,o)  ",
    };
    let wings = if state == State::Working && matches!(frame, 1 | 2) {
        " \\|_|/  "
    } else {
        " /|_|\\  "
    };
    ["  .-.   ", face, wings, "  / \\   "]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pose_step_skips_idle_hold_and_obeys_tuned_cycles() {
        let mut pip = Pip::new(Mode::Text, false);
        assert_eq!(
            pip.next_pose(State::Idle, Duration::ZERO),
            Duration::from_millis(4224)
        );
        let mut timing = super::super::motion::Timings::default();
        timing.cycles_ms[0] = 2200;
        pip.set_timings(&timing);
        assert_eq!(
            pip.next_pose(State::Idle, Duration::ZERO),
            Duration::from_millis(2112)
        );
        assert!(timing.valid());
        timing.cycles_ms[0] = 0;
        assert!(!timing.valid());
    }
    #[test]
    fn text_frames_keep_body_and_feet_anchored() {
        let resting = ascii(State::Idle, 0);
        for state in [
            State::Idle,
            State::Listening,
            State::Thinking,
            State::Working,
        ] {
            for frame in 0..4 {
                let bird = ascii(state, frame);
                assert!(bird.iter().all(|row| row.len() == WIDTH as usize));
                assert_eq!(bird[0], resting[0]);
                assert_eq!(bird[3], resting[3]);
                assert_eq!(&bird[2][2..5], "|_|");
            }
        }
        assert_eq!(ascii(State::Working, 1), ascii(State::Working, 2));
        assert_eq!(ascii(State::Working, 0), ascii(State::Working, 3));
    }
    #[test]
    fn gestures_keep_text_inside_the_avatar_bounds() {
        for frame in (16..20).chain(28..32).chain(4..8) {
            let bird = ascii_frame(frame);
            assert!(bird.iter().all(|row| row.len() == WIDTH as usize));
            assert_eq!(bird[3], ascii(State::Idle, 0)[3]);
        }
    }
    #[test]
    fn atlas_frames_keep_alpha_and_native_timing() {
        let frames = encode_frames(SHEET).unwrap();
        assert_eq!(frames.len(), 32);
        let first = image::load_from_memory(&STANDARD.decode(&frames[0]).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(first.dimensions(), (32, 32));
        assert!(first.pixels().any(|p| p[3] == 0));
        assert_ne!(frames[0], frames[3]);
        assert_ne!(frames[8], frames[12]);
        assert_eq!(State::Idle.column(Duration::from_millis(4224), false), 3);
        assert_eq!(State::Idle.column(Duration::from_millis(4400), false), 0);
        assert_eq!(State::Thinking.column(Duration::from_millis(400), false), 1);
        assert_eq!(State::Working.column(Duration::from_millis(160), false), 1);
        assert_eq!(State::Working.column(Duration::from_millis(480), true), 0);
        assert!(encode_frames(b"broken").is_err());
    }
    #[test]
    fn auto_detection_is_conservative_and_overridable() {
        let resolve = |pairs: &[(&str, &str)]| {
            detect(Mode::Auto, |key| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string())
            })
        };
        assert_eq!(resolve(&[]), Mode::Text);
        assert_eq!(resolve(&[("TERM_PROGRAM", "Apple_Terminal")]), Mode::Text);
        assert_eq!(resolve(&[("TERM_PROGRAM", "iTerm.app")]), Mode::Iterm);
        assert_eq!(resolve(&[("TERM_PROGRAM", "ghostty")]), Mode::Kitty);
        assert_eq!(resolve(&[("TERM", "xterm-kitty")]), Mode::Kitty);
        assert_eq!(
            resolve(&[("TERM", "xterm-kitty"), ("TMUX", "yes")]),
            Mode::Text
        );
        assert_eq!(detect(Mode::Off, |_| Some("anything".into())), Mode::Off);
    }
    #[test]
    fn kitty_caches_frames_and_deletes_only_owned_images() {
        let mut pip = Pip::new(Mode::Kitty, true);
        let mut out = Vec::new();
        pip.draw(&mut out, State::Idle, 0, 5, false).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("a=t,t=d,f=100"));
        out.clear();
        pip.draw(&mut out, State::Idle, 0, 5, false).unwrap();
        assert!(out.is_empty());
        pip.draw(&mut out, State::Idle, 0, 6, true).unwrap();
        let output = String::from_utf8_lossy(&out);
        assert!(!output.contains("a=t,"));
        assert!(output.contains("a=p,"));
        assert!(output.contains("d=i,"));
        out.clear();
        pip.cleanup().write(&mut out).unwrap();
        assert_eq!(String::from_utf8_lossy(&out).matches("d=I,i=").count(), 32);
        assert!(!String::from_utf8_lossy(&out).contains("d=A"));
    }
    #[test]
    fn text_and_off_emit_no_image_protocol_and_iterm_is_inline() {
        for mode in [Mode::Text, Mode::Off] {
            let mut pip = Pip::new(mode, false);
            let mut out = Vec::new();
            pip.draw(&mut out, State::Working, 0, 4, false).unwrap();
            pip.cleanup().write(&mut out).unwrap();
            let output = String::from_utf8_lossy(&out);
            assert!(!output.contains("\x1b_G"));
            assert!(!output.contains("1337;"));
            if mode == Mode::Off {
                assert!(out.is_empty());
            }
        }
        let mut pip = Pip::new(Mode::Iterm, true);
        let mut out = Vec::new();
        pip.draw(&mut out, State::Thinking, 0, 4, false).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("File=inline=1;width=8;height=4"));
        let size = STANDARD.decode(&pip.frames[8]).unwrap().len();
        assert!(String::from_utf8_lossy(&out).contains(&format!("name=cGlwLnBuZw==;size={size}:")));
    }
    #[test]
    fn kitty_payloads_are_chunked_on_base64_boundaries() {
        let mut out = Vec::new();
        transmit_kitty(&mut out, 42, &"a".repeat(9000)).unwrap();
        let output = String::from_utf8(out).unwrap();
        assert_eq!(output.matches("m=1;").count(), 2);
        assert_eq!(output.matches("m=0;").count(), 1);
    }
}
