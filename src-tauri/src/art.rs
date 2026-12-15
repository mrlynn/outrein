//! Terminal art for the command line: the 01A mark and wordmark, and ASCII
//! takes on the app's engraved plates (`src/art/engrave.ts`) and empty-state
//! vignettes (`src/art/vignette.ts`).
//!
//! Art never goes into the JSON on stdout. Commands print it to stderr, and
//! only when stderr is a terminal; `openharness art` prints it to stdout
//! because that is all it does. Colour follows the usual conventions:
//! `NO_COLOR` turns it off, `CLICOLOR_FORCE`/`FORCE_COLOR` turn it on, and
//! otherwise it is on for a terminal whose `TERM` isn't `dumb`. The block-glyph
//! logo needs a UTF-8 locale; elsewhere, or with `OPENHARNESS_ASCII=1`, the
//! plain-ASCII outline takes its place. The plates are ASCII already.

use std::io::IsTerminal;

const MARK: &str = include_str!("art/mark.txt");
const MARK_SMALL: &str = include_str!("art/mark-small.txt");
const WORDMARK: &str = include_str!("art/wordmark.txt");
const MARK_ASCII: &str = include_str!("art/mark-ascii.txt");
const WORDMARK_ASCII: &str = include_str!("art/wordmark-ascii.txt");
const DAWN: &str = include_str!("art/dawn.txt");
const NIGHT: &str = include_str!("art/night.txt");
const DREAMING: &str = include_str!("art/dreaming.txt");
const TREE: &str = include_str!("art/tree.txt");
const PATH: &str = include_str!("art/path.txt");
const LANTERN: &str = include_str!("art/lantern.txt");
const FIELDS: &str = include_str!("art/fields.txt");
const WINDMILL: &str = include_str!("art/windmill.txt");
const DUSK: &str = include_str!("art/dusk.txt");
const WINDOW: &str = include_str!("art/window.txt");
const HARBOR: &str = include_str!("art/harbor.txt");
const GATE: &str = include_str!("art/gate.txt");

const TAGLINE: &str = "open-weight agent harness";

/// Everything `openharness art` can print.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Piece {
    /// The mark and wordmark, sized to the terminal.
    Logo,
    /// The big lockup: mark beside the block wordmark (about 100 columns).
    Banner,
    /// The small mark with the name and tagline beside it.
    Compact,
    /// Sunrise over the hills, from the home screen.
    Dawn,
    /// The same land under a crescent moon.
    Night,
    /// Night land under slow cloud banks, from Sleep.
    Dreaming,
    /// Empty-state vignette: a tree on a knoll.
    Tree,
    /// Empty-state vignette: a path toward a low sun.
    Path,
    /// Empty-state vignette: a lantern on a post.
    Lantern,
    /// Greeting plate: a field in rows under the sun, for a project under way.
    Fields,
    /// Greeting plate: a windmill turning, while threads work.
    Windmill,
    /// Greeting plate: cottages at dusk with smoke rising, for the evening.
    Dusk,
    /// Greeting plate: a night window with a cup and a candle, for late hours.
    Window,
    /// Greeting plate: a sailboat on a lake, for the weekend.
    Harbor,
    /// Greeting plate: a gate open on a path, for a return after days away.
    Gate,
}

impl Piece {
    pub const ALL: [Piece; 15] = [
        Piece::Logo,
        Piece::Banner,
        Piece::Compact,
        Piece::Dawn,
        Piece::Night,
        Piece::Dreaming,
        Piece::Tree,
        Piece::Path,
        Piece::Lantern,
        Piece::Fields,
        Piece::Windmill,
        Piece::Dusk,
        Piece::Window,
        Piece::Harbor,
        Piece::Gate,
    ];
}

/// How a piece is drawn: which glyphs, whether in colour, and how wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub color: Color,
    /// Block glyphs (▀▄█) for the logo; false keeps every line plain ASCII.
    pub unicode: bool,
    /// Columns available. Wider art is cropped from both sides, which suits
    /// the plates since they taper to a point at each end.
    pub width: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    None,
    /// 256-colour palette, for terminals that don't say they do 24-bit.
    Ansi256,
    TrueColor,
}

impl Style {
    /// The style for a stream, from the environment.
    pub fn detect(is_tty: bool, fd: Fd) -> Style {
        let env = |k: &str| std::env::var(k).ok();
        Style {
            color: detect_color(is_tty, &env),
            unicode: detect_unicode(&env),
            width: terminal_width(fd)
                .or_else(|| env("COLUMNS").and_then(|c| c.trim().parse().ok()))
                .unwrap_or(80),
        }
    }

    pub fn plain(width: usize) -> Style {
        Style {
            color: Color::None,
            unicode: false,
            width,
        }
    }
}

fn detect_color(is_tty: bool, env: &dyn Fn(&str) -> Option<String>) -> Color {
    // https://no-color.org: any non-empty value turns colour off.
    if env("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return Color::None;
    }
    let forced = ["CLICOLOR_FORCE", "FORCE_COLOR"]
        .iter()
        .any(|k| env(k).is_some_and(|v| !v.is_empty() && v != "0"));
    if !forced && (!is_tty || env("TERM").as_deref() == Some("dumb")) {
        return Color::None;
    }
    match env("COLORTERM").as_deref() {
        Some("truecolor" | "24bit") => Color::TrueColor,
        _ => Color::Ansi256,
    }
}

fn detect_unicode(env: &dyn Fn(&str) -> Option<String>) -> bool {
    if env("OPENHARNESS_ASCII").is_some_and(|v| !v.is_empty() && v != "0") {
        return false;
    }
    // The first locale variable that is set wins, as in setlocale(3).
    ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|k| env(k).filter(|v| !v.is_empty()))
        .map(|v| {
            let v = v.to_ascii_lowercase();
            v.contains("utf-8") || v.contains("utf8")
        })
        // macOS Terminal and iTerm set LANG; with nothing set, assume a modern terminal.
        .unwrap_or(cfg!(target_os = "macos"))
}

#[derive(Clone, Copy, Debug)]
pub enum Fd {
    Stdout,
    Stderr,
}

#[cfg(unix)]
fn terminal_width(fd: Fd) -> Option<usize> {
    let fd = match fd {
        Fd::Stdout => libc::STDOUT_FILENO,
        Fd::Stderr => libc::STDERR_FILENO,
    };
    let mut ws = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCGWINSZ only writes a winsize into the struct we pass.
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    (ok && ws.ws_col > 0).then_some(ws.ws_col as usize)
}

#[cfg(not(unix))]
fn terminal_width(_fd: Fd) -> Option<usize> {
    None
}

// Brand green, light enough to read on dark terminals and dark enough on light ones.
const GREEN_TRUE: &str = "\x1b[38;2;34;160;110m";
const GREEN_256: &str = "\x1b[38;5;36m";
const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";

fn green(style: &Style) -> &'static str {
    match style.color {
        Color::None => "",
        Color::Ansi256 => GREEN_256,
        Color::TrueColor => GREEN_TRUE,
    }
}

fn paint(style: &Style, code: &str, text: &str) -> String {
    if style.color == Color::None || text.is_empty() {
        text.to_string()
    } else {
        format!("{code}{text}{RESET}")
    }
}

fn lines(art: &str) -> Vec<&str> {
    art.lines().collect()
}

fn width_of(s: &str) -> usize {
    s.chars().count()
}

/// Puts `right` beside `left`, starting at row `top`, `gap` columns apart.
fn beside(style: &Style, left: &[&str], right: &[String], top: usize, gap: usize) -> String {
    let w = left.iter().map(|l| width_of(l)).max().unwrap_or(0);
    let rows = left.len().max(top + right.len());
    let mut out = String::new();
    for i in 0..rows {
        let l = left.get(i).copied().unwrap_or("");
        let r = i.checked_sub(top).and_then(|j| right.get(j));
        let mut line = paint(style, green(style), l);
        if let Some(r) = r.filter(|r| !r.is_empty()) {
            line.push_str(&" ".repeat(w - width_of(l) + gap));
            line.push_str(r);
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn banner(style: &Style) -> String {
    if style.unicode {
        let word: Vec<String> = lines(WORDMARK)
            .iter()
            .map(|l| paint(style, BOLD, l))
            .collect();
        beside(style, &lines(MARK), &word, 3, 3)
    } else {
        let word: Vec<String> = lines(WORDMARK_ASCII)
            .iter()
            .map(|l| paint(style, BOLD, l))
            .collect();
        beside(style, &lines(MARK_ASCII), &word, 1, 2)
    }
}

fn compact(style: &Style) -> String {
    let text = vec![
        paint(style, BOLD, "OpenHarness"),
        paint(style, DIM, TAGLINE),
        paint(style, DIM, &format!("v{}", env!("CARGO_PKG_VERSION"))),
    ];
    if style.unicode {
        beside(style, &lines(MARK_SMALL), &text, 2, 2)
    } else {
        beside(style, &lines(MARK_ASCII), &text, 2, 3)
    }
}

/// The widest logo that fits: the banner, else the compact lockup, else one line.
fn logo(style: &Style) -> String {
    let widest = |text: String| text.lines().map(width_of).max().unwrap_or(0);
    let plain = Style {
        color: Color::None,
        ..*style
    };
    if style.width >= widest(banner(&plain)) {
        banner(style)
    } else if style.width >= widest(compact(&plain)) {
        compact(style)
    } else {
        format!(
            "{} {}\n",
            paint(style, green(style), "(H)"),
            paint(style, BOLD, "OpenHarness")
        )
    }
}

/// A plate or vignette in green, the hatching a shade fainter than the outlines.
fn plate(style: &Style, art: &str) -> String {
    let rows = lines(art);
    let w = rows.iter().map(|l| width_of(l)).max().unwrap_or(0);
    // Crop evenly from both sides when the terminal is narrower than the plate.
    let cut = w.saturating_sub(style.width) / 2;
    let keep = style.width.min(w);
    let mut out = String::new();
    for row in rows {
        let row: String = row.chars().skip(cut).take(keep).collect();
        if style.color == Color::None {
            out.push_str(row.trim_end());
        } else {
            let g = green(style);
            let mut faint = None;
            for ch in row.trim_end().chars() {
                let hatch = matches!(ch, '-' | '=' | '~');
                if ch != ' ' && faint != Some(hatch) {
                    out.push_str(RESET);
                    out.push_str(g);
                    if hatch {
                        out.push_str(DIM);
                    }
                    faint = Some(hatch);
                }
                out.push(ch);
            }
            if faint.is_some() {
                out.push_str(RESET);
            }
        }
        out.push('\n');
    }
    out
}

/// Draws a piece as text, ending in a newline.
pub fn render(piece: Piece, style: &Style) -> String {
    match piece {
        Piece::Logo => logo(style),
        Piece::Banner => banner(style),
        Piece::Compact => compact(style),
        Piece::Dawn => plate(style, DAWN),
        Piece::Night => plate(style, NIGHT),
        Piece::Dreaming => plate(style, DREAMING),
        Piece::Tree => plate(style, TREE),
        Piece::Path => plate(style, PATH),
        Piece::Lantern => plate(style, LANTERN),
        Piece::Fields => plate(style, FIELDS),
        Piece::Windmill => plate(style, WINDMILL),
        Piece::Dusk => plate(style, DUSK),
        Piece::Window => plate(style, WINDOW),
        Piece::Harbor => plate(style, HARBOR),
        Piece::Gate => plate(style, GATE),
    }
}

/// Prints a piece to stderr with a blank line after it, but only when stderr
/// is a terminal, so logs and pipes stay clean.
pub fn eprint_if_tty(piece: Piece) {
    let stderr = std::io::stderr();
    if !stderr.is_terminal() {
        return;
    }
    let style = Style::detect(true, Fd::Stderr);
    eprintln!("{}", render(piece, &style));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn no_color_wins_over_force() {
        let env = env_of(&[
            ("NO_COLOR", "1"),
            ("CLICOLOR_FORCE", "1"),
            ("COLORTERM", "truecolor"),
        ]);
        assert_eq!(detect_color(true, &env), Color::None);
    }

    #[test]
    fn empty_no_color_is_ignored() {
        let env = env_of(&[
            ("NO_COLOR", ""),
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
        ]);
        assert_eq!(detect_color(true, &env), Color::TrueColor);
    }

    #[test]
    fn colour_needs_a_terminal_unless_forced() {
        assert_eq!(
            detect_color(false, &env_of(&[("TERM", "xterm")])),
            Color::None
        );
        assert_eq!(
            detect_color(true, &env_of(&[("TERM", "dumb")])),
            Color::None
        );
        assert_eq!(
            detect_color(true, &env_of(&[("TERM", "xterm")])),
            Color::Ansi256
        );
        assert_eq!(
            detect_color(false, &env_of(&[("FORCE_COLOR", "1")])),
            Color::Ansi256
        );
        assert_eq!(
            detect_color(false, &env_of(&[("FORCE_COLOR", "0")])),
            Color::None
        );
    }

    #[test]
    fn unicode_follows_the_locale() {
        assert!(detect_unicode(&env_of(&[("LANG", "en_US.UTF-8")])));
        assert!(!detect_unicode(&env_of(&[("LANG", "C")])));
        assert!(!detect_unicode(&env_of(&[
            ("LC_ALL", "C"),
            ("LANG", "en_US.UTF-8")
        ])));
        assert!(!detect_unicode(&env_of(&[
            ("LANG", "en_US.UTF-8"),
            ("OPENHARNESS_ASCII", "1")
        ])));
    }

    #[test]
    fn plain_output_is_ascii_without_escapes() {
        for piece in Piece::ALL {
            let text = render(piece, &Style::plain(200));
            assert!(text.is_ascii(), "{piece:?} is not plain ASCII");
            assert!(!text.contains('\x1b'), "{piece:?} has escapes");
        }
    }

    #[test]
    fn colour_is_reset_on_every_line() {
        let style = Style {
            color: Color::TrueColor,
            unicode: true,
            width: 200,
        };
        for piece in Piece::ALL {
            for line in render(piece, &style).lines() {
                if line.contains('\x1b') {
                    assert!(line.ends_with(RESET), "{piece:?}: {line:?}");
                }
            }
        }
    }

    #[test]
    fn logo_fits_the_width() {
        for unicode in [true, false] {
            for width in [30, 44, 60, 80, 120] {
                let style = Style {
                    color: Color::None,
                    unicode,
                    width,
                };
                let text = render(Piece::Logo, &style);
                let widest = text.lines().map(width_of).max().unwrap_or(0);
                assert!(
                    widest <= width,
                    "unicode={unicode} width={width}: {widest} columns"
                );
            }
        }
    }

    #[test]
    fn plates_crop_to_the_width() {
        for piece in [Piece::Dawn, Piece::Night, Piece::Dreaming] {
            let text = render(piece, &Style::plain(60));
            assert!(text.lines().all(|l| width_of(l) <= 60), "{piece:?}");
            // Cropping keeps the middle: the sun or moon stays in view.
            assert!(text.contains("=="), "{piece:?}");
        }
    }

    #[test]
    fn every_plate_fits_eighty_columns() {
        for piece in Piece::ALL {
            if matches!(piece, Piece::Logo | Piece::Banner) {
                continue;
            }
            let text = render(piece, &Style::plain(1000));
            let widest = text.lines().map(width_of).max().unwrap_or(0);
            assert!(widest <= 80, "{piece:?} is {widest} columns");
        }
    }
}
