//! One Talk turn, from the pause that ends the person's words to the first
//! sound of the reply. The same numbers go to the Talk screen and to the log.

use std::io::Write;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TalkTiming {
    pub pause_ms: Option<u64>,
    pub transcribe_ms: Option<u64>,
    pub route_ms: Option<u64>,
    pub route: Option<String>,
    pub voice_first_ms: Option<u64>,
    pub main_wait_ms: Option<u64>,
    pub prompt_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub first_token_ms: Option<u64>,
    pub tokens_per_sec: Option<f64>,
    pub tts_first_ms: Option<u64>,
    pub total_ms: Option<u64>,
    pub voice_model: Option<String>,
    pub voice_warm: Option<bool>,
    pub main_model: Option<String>,
    pub main_warm: Option<bool>,
    pub tts_model: Option<String>,
    pub tts_warm: Option<bool>,
    pub memory_pressure: Option<String>,
    pub swap_used_mb: Option<f64>,
}

struct Clock {
    pause: Instant,
    pause_at: SystemTime,
    transcribed: Option<Instant>,
    routed: Option<Instant>,
    voice_first: Option<Instant>,
    main_queued: Option<Instant>,
    first_token: Option<Instant>,
    tts_first: Option<Instant>,
    timing: TalkTiming,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);

fn ms(from: Instant, to: Instant) -> u64 {
    to.saturating_duration_since(from).as_millis() as u64
}

/// The pause ended. A new turn starts here.
pub fn pause() {
    let (pressure, swap) = memory_now();
    *CLOCK.lock().unwrap() = Some(Clock {
        pause: Instant::now(),
        pause_at: SystemTime::now(),
        transcribed: None,
        routed: None,
        voice_first: None,
        main_queued: None,
        first_token: None,
        tts_first: None,
        timing: TalkTiming {
            pause_ms: Some(0),
            memory_pressure: pressure,
            swap_used_mb: swap,
            ..TalkTiming::default()
        },
    });
}

fn with(f: impl FnOnce(&mut Clock)) {
    if let Some(clock) = CLOCK.lock().unwrap().as_mut() {
        f(clock);
    }
}

/// The words are written down.
pub fn transcribed() {
    with(|c| {
        let now = Instant::now();
        c.transcribed = Some(now);
        c.timing.transcribe_ms = Some(ms(c.pause, now));
    });
}

/// Chat, work, or the full chat model.
pub fn routed(route: &str) {
    with(|c| {
        let now = Instant::now();
        c.routed = Some(now);
        let from = c.transcribed.unwrap_or(c.pause);
        c.timing.route_ms = Some(ms(from, now));
        c.timing.route = Some(route.into());
    });
}

pub fn voice_model(name: &str, warm: bool) {
    with(|c| {
        c.timing.voice_model = Some(name.into());
        c.timing.voice_warm = Some(warm);
    });
}

/// The voice model wrote its first words.
pub fn voice_first() {
    with(|c| {
        if c.voice_first.is_some() {
            return;
        }
        let now = Instant::now();
        c.voice_first = Some(now);
        c.timing.voice_first_ms = Some(ms(c.pause, now));
    });
}

/// The chat model was asked, and may still be loading or busy.
pub fn main_queued(name: &str, warm: bool) {
    with(|c| {
        c.main_queued = Some(Instant::now());
        c.timing.main_model = Some(name.into());
        c.timing.main_warm = Some(warm);
    });
}

/// The chat model wrote its first words.
pub fn first_token() {
    with(|c| {
        if c.first_token.is_some() {
            return;
        }
        let now = Instant::now();
        c.first_token = Some(now);
        c.timing.first_token_ms = Some(ms(c.pause, now));
        if let Some(queued) = c.main_queued {
            c.timing.main_wait_ms = Some(ms(queued, now));
        }
    });
}

/// Prompt processing and speed from the same stats the rest of the app keeps.
pub fn model_stats(
    prompt_tokens: Option<u64>,
    prompt_ns: Option<u64>,
    eval_count: Option<u64>,
    eval_ns: Option<u64>,
    load_ns: Option<u64>,
) {
    with(|c| {
        if c.timing.prompt_tokens.is_none() {
            c.timing.prompt_tokens = prompt_tokens;
        }
        if c.timing.prompt_ms.is_none() {
            c.timing.prompt_ms = prompt_ns.map(|n| n / 1_000_000);
        }
        if let (Some(n), Some(ns)) = (eval_count, eval_ns)
            && ns > 0
        {
            c.timing.tokens_per_sec = Some(n as f64 / (ns as f64 / 1e9));
        }
        if let Some(load) = load_ns {
            c.timing.main_warm = Some(load < 500_000_000);
        }
    });
    // First sound can land before the model finishes, so write the log again
    // once prompt size and speed are known.
    if snapshot().is_some_and(|t| t.tts_first_ms.is_some()) {
        write_log();
    }
}

/// True when this saved run started after the current pause, so an earlier
/// turn's prompt size is not copied onto this one.
pub fn trace_belongs(created_at: &str) -> bool {
    let Some(pause_at) = CLOCK.lock().unwrap().as_ref().map(|c| c.pause_at) else {
        return false;
    };
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(created_at) else {
        return false;
    };
    at.with_timezone(&chrono::Utc) >= chrono::DateTime::<chrono::Utc>::from(pause_at)
}

/// Fill prompt and load from the chat trace, the same samples the board uses.
pub fn from_trace(steps: &[crate::trace::TraceStep]) {
    let samples = crate::trace::timing_samples(steps);
    let Some(first) = samples.first() else {
        return;
    };
    model_stats(
        first.prompt_tokens,
        first.prompt_eval_ns,
        first.completion_tokens,
        first.eval_ns,
        first.load_ns,
    );
}

pub fn tts_model(name: &str, warm: bool) {
    with(|c| {
        c.timing.tts_model = Some(name.into());
        c.timing.tts_warm = Some(warm);
    });
}

/// The first sound of the reply.
pub fn tts_first() {
    let mut first = false;
    with(|c| {
        if c.tts_first.is_some() {
            return;
        }
        let now = Instant::now();
        c.tts_first = Some(now);
        c.timing.tts_first_ms = Some(ms(c.pause, now));
        c.timing.total_ms = Some(ms(c.pause, now));
        first = true;
    });
    if first {
        write_log();
    }
}

fn write_log() {
    let Some(timing) = snapshot() else {
        return;
    };
    let line = log_line(&timing);
    eprintln!("{line}");
    log_to_disk(&line);
}

pub fn snapshot() -> Option<TalkTiming> {
    CLOCK.lock().unwrap().as_ref().map(|c| c.timing.clone())
}

fn log_line(t: &TalkTiming) -> String {
    format!(
        "talk-timing pause={}ms transcribe={}ms route={} {} voice_first={}ms main_wait={}ms prompt={}ms/{}tok first_token={}ms {:.1}tok/s tts={}ms total={}ms voice={} {} main={} {} tts={} {} memory={} swap={}MB",
        show(t.pause_ms),
        show(t.transcribe_ms),
        show(t.route_ms),
        t.route.as_deref().unwrap_or("-"),
        show(t.voice_first_ms),
        show(t.main_wait_ms),
        show(t.prompt_ms),
        t.prompt_tokens
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".into()),
        show(t.first_token_ms),
        t.tokens_per_sec.unwrap_or(0.0),
        show(t.tts_first_ms),
        show(t.total_ms),
        t.voice_model.as_deref().unwrap_or("-"),
        warm(t.voice_warm),
        t.main_model.as_deref().unwrap_or("-"),
        warm(t.main_warm),
        t.tts_model.as_deref().unwrap_or("-"),
        warm(t.tts_warm),
        t.memory_pressure.as_deref().unwrap_or("-"),
        t.swap_used_mb
            .map(|n| format!("{n:.0}"))
            .unwrap_or_else(|| "-".into()),
    )
}

fn show(ms: Option<u64>) -> String {
    ms.map(|n| n.to_string()).unwrap_or_else(|| "-".into())
}

fn warm(flag: Option<bool>) -> &'static str {
    match flag {
        Some(true) => "warm",
        Some(false) => "cold",
        None => "-",
    }
}

fn log_to_disk(line: &str) {
    let Some(dir) = data_dir() else {
        return;
    };
    let path = dir.join("talk-timing.log");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn data_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(std::path::PathBuf::from(home).join("Library/Application Support/com.outrein.app"))
}

fn memory_now() -> (Option<String>, Option<f64>) {
    (pressure(), swap_used_mb())
}

#[cfg(target_os = "macos")]
fn pressure() -> Option<String> {
    let mut level: i32 = 0;
    let mut size = std::mem::size_of::<i32>();
    let name = std::ffi::CString::new("kern.memorystatus_vm_pressure_level").ok()?;
    let ok = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut level as *mut i32).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok != 0 {
        return None;
    }
    Some(
        match level {
            1 => "normal",
            2 => "warn",
            4 => "critical",
            _ => "unknown",
        }
        .into(),
    )
}

#[cfg(not(target_os = "macos"))]
fn pressure() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn swap_used_mb() -> Option<f64> {
    let mut usage = libc::xsw_usage {
        xsu_total: 0,
        xsu_avail: 0,
        xsu_used: 0,
        xsu_pagesize: 0,
        xsu_encrypted: 0,
    };
    let mut size = std::mem::size_of::<libc::xsw_usage>();
    let name = std::ffi::CString::new("vm.swapusage").ok()?;
    let ok = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut usage as *mut libc::xsw_usage).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok != 0 {
        return None;
    }
    Some(usage.xsu_used as f64 / (1024.0 * 1024.0))
}

#[cfg(not(target_os = "macos"))]
fn swap_used_mb() -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each test owns a complete turn. CLOCK only locks individual operations,
    // so another test's pause() could otherwise replace a turn between calls.
    static TURN: Mutex<()> = Mutex::new(());

    #[test]
    fn a_turn_records_the_wait_from_the_pause_to_the_first_sound() {
        let _turn = TURN.lock().unwrap();
        pause();
        transcribed();
        routed("chat");
        voice_model("Qwen2.5-0.5B-Instruct", true);
        voice_first();
        tts_model("Kokoro-82M", true);
        tts_first();
        let got = snapshot().unwrap();
        assert_eq!(got.route.as_deref(), Some("chat"));
        assert!(got.transcribe_ms.is_some());
        assert!(got.voice_first_ms.is_some());
        assert!(got.total_ms.is_some());
        assert_eq!(got.tts_warm, Some(true));
        assert!(log_line(&got).contains("talk-timing"));
    }

    #[test]
    fn the_first_sound_is_kept_when_later_pieces_play() {
        let _turn = TURN.lock().unwrap();
        pause();
        tts_first();
        let first = snapshot().unwrap().total_ms;
        tts_first();
        assert_eq!(snapshot().unwrap().total_ms, first);
    }

    #[test]
    fn an_earlier_turn_is_not_used_for_this_pause() {
        let _turn = TURN.lock().unwrap();
        pause();
        assert!(!trace_belongs("2020-01-01T00:00:00Z"));
        let later = (chrono::Utc::now() + chrono::Duration::seconds(1)).to_rfc3339();
        assert!(trace_belongs(&later));
    }
}
