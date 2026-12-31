//! Voice cut-in, with no Mac and no microphone in it: whether the person has
//! started talking over Pip, and the sound from just before that so the first
//! word is not lost.
//!
//! Possible speech only ducks Pip. Playback stops after confirmed speech:
//! voiced frames that last long enough for the sensitivity, or words the
//! speech recognizer wrote down. Coughs, clicks, music, a door and a far
//! voice stay below that bar. The room's noise floor is followed both while
//! Pip is quiet and while he speaks.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};

use super::sound::RATE;

/// 20 ms at 16 kHz, the same frames the pause cutter uses.
const FRAME: usize = 320;
/// Kept from before the cut-in, so the first consonant survives.
const HOLD: usize = RATE as usize; // 1 second
/// If nothing is confirmed, restore the volume after this many frames (~1 s).
const GIVE_UP: usize = 50;
/// Pitch search: 80–400 Hz at 16 kHz.
const LAG_MIN: usize = 40;
const LAG_MAX: usize = 200;

/// How readily Talk treats sound as a cut-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensitivity {
    Low,
    Normal,
    High,
}

impl Sensitivity {
    pub fn from_name(name: &str) -> Self {
        match name {
            "high" => Self::High,
            "normal" => Self::Normal,
            _ => Self::Low,
        }
    }

    /// Voiced frames needed to confirm without words. Low waits longest.
    fn need(self) -> usize {
        match self {
            Self::Low => 35,    // 700 ms
            Self::Normal => 28, // 560 ms
            Self::High => 25,   // 500 ms
        }
    }

    /// How far above the noise floor a frame must sit.
    fn margin(self) -> f32 {
        match self {
            Self::Low => 4.5,
            Self::Normal => 3.8,
            Self::High => 3.2,
        }
    }
}

static SENSITIVITY: AtomicU8 = AtomicU8::new(0);

pub fn set_sensitivity(name: &str) {
    let n = match Sensitivity::from_name(name) {
        Sensitivity::Low => 0,
        Sensitivity::Normal => 1,
        Sensitivity::High => 2,
    };
    SENSITIVITY.store(n, Ordering::Relaxed);
}

pub fn sensitivity() -> Sensitivity {
    match SENSITIVITY.load(Ordering::Relaxed) {
        2 => Sensitivity::High,
        1 => Sensitivity::Normal,
        _ => Sensitivity::Low,
    }
}

/// What this stretch of sound asks Talk to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    None,
    /// Possible speech: lower Pip's volume and keep listening.
    Duck,
    /// Confirmed speech: stop playback and take the person's turn.
    Confirm,
    /// Nothing confirmed: restore the volume and carry on.
    Restore,
}

/// Hears a cut-in in 16 kHz mono sound.
pub struct Detector {
    partial: Vec<f32>,
    voiced: usize,
    ducked: usize,
    quiet: usize,
    fired: bool,
    ducking: bool,
    pip_talking: bool,
    /// Noise floor while Pip is silent, and while he speaks.
    floor_still: f32,
    floor_talk: f32,
    sensitivity: Sensitivity,
    /// Recent frame loudness, so a steady tone or chord is not taken for speech.
    recent: [f32; 16],
    recent_n: usize,
    recent_i: usize,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    pub fn new() -> Self {
        Self {
            partial: Vec::new(),
            voiced: 0,
            ducked: 0,
            quiet: 0,
            fired: false,
            ducking: false,
            pip_talking: false,
            floor_still: 0.004,
            floor_talk: 0.006,
            sensitivity: sensitivity(),
            recent: [0.0; 16],
            recent_n: 0,
            recent_i: 0,
        }
    }

    #[cfg(test)]
    pub fn with_sensitivity(sensitivity: Sensitivity) -> Self {
        let mut d = Self::new();
        d.sensitivity = sensitivity;
        d
    }

    /// After Pip stops, or a cut-in has already been taken.
    pub fn reset(&mut self) {
        self.partial.clear();
        self.voiced = 0;
        self.ducked = 0;
        self.quiet = 0;
        self.fired = false;
        self.ducking = false;
        self.recent = [0.0; 16];
        self.recent_n = 0;
        self.recent_i = 0;
    }

    /// Follow a setting changed while Talk is open.
    pub fn sync_sensitivity(&mut self) {
        self.sensitivity = sensitivity();
    }

    pub fn set_pip_talking(&mut self, on: bool) {
        self.pip_talking = on;
    }

    #[cfg(test)]
    pub fn ducking(&self) -> bool {
        self.ducking
    }

    /// Words from the speech recognizer. Two words, or a short command, confirm.
    pub fn words(&mut self, text: &str) -> Cue {
        if self.fired || !self.ducking {
            return Cue::None;
        }
        if words_confirm(text) {
            self.fired = true;
            self.ducking = false;
            self.partial.clear();
            Cue::Confirm
        } else {
            Cue::None
        }
    }

    /// The next cue from this stretch of sound.
    pub fn push(&mut self, samples: &[f32]) -> Cue {
        if self.fired {
            return Cue::None;
        }
        self.partial.extend_from_slice(samples);
        let whole = self.partial.len() / FRAME * FRAME;
        let frames: Vec<f32> = self.partial.drain(..whole).collect();
        let mut cue = Cue::None;
        for frame in frames.as_chunks::<FRAME>().0 {
            cue = merge(cue, self.frame(frame));
            if cue == Cue::Confirm {
                self.partial.clear();
                break;
            }
        }
        cue
    }

    fn frame(&mut self, frame: &[f32]) -> Cue {
        let feat = features(frame);
        self.follow_floor(feat.rms, feat.voiced);
        self.recent[self.recent_i] = feat.rms;
        self.recent_i = (self.recent_i + 1) % self.recent.len();
        self.recent_n = (self.recent_n + 1).min(self.recent.len());
        let floor = if self.pip_talking {
            self.floor_talk
        } else {
            self.floor_still
        };
        let loud = feat.rms > (floor * self.sensitivity.margin()).max(0.012);
        // Speech rises and falls with syllables. A held note or a chord does not.
        let speech = loud && feat.voiced && feat.speech_band && self.modulated();

        if speech {
            self.voiced += 1;
            self.quiet = 0;
            if !self.ducking {
                self.ducking = true;
                self.ducked = 1;
                return Cue::Duck;
            }
            self.ducked += 1;
            if self.voiced >= self.sensitivity.need() {
                self.fired = true;
                self.ducking = false;
                return Cue::Confirm;
            }
            Cue::None
        } else {
            if self.ducking {
                self.ducked += 1;
                self.quiet += 1;
                // Short command: enough close voiced speech, then a pause.
                if self.voiced >= 12
                    && self.quiet >= 8
                    && feat.rms < floor * 2.5
                    && (self.sensitivity == Sensitivity::High || self.voiced >= 14)
                {
                    self.fired = true;
                    self.ducking = false;
                    return Cue::Confirm;
                }
                if self.ducked >= GIVE_UP {
                    self.reset();
                    return Cue::Restore;
                }
                // A gap inside a word is fine; a long unvoiced stretch is not.
                if self.quiet >= 12 {
                    self.voiced = 0;
                }
                Cue::None
            } else {
                self.voiced = 0;
                self.quiet = 0;
                Cue::None
            }
        }
    }

    fn modulated(&self) -> bool {
        if self.recent_n < self.recent.len() {
            return true;
        }
        let n = self.recent.len() as f32;
        let mean = self.recent.iter().sum::<f32>() / n;
        if mean < 0.008 {
            return true;
        }
        let var = self
            .recent
            .iter()
            .map(|v| (v - mean) * (v - mean))
            .sum::<f32>()
            / n;
        (var.sqrt() / mean) > 0.08
    }

    fn follow_floor(&mut self, rms: f32, voiced: bool) {
        let slot = if self.pip_talking {
            &mut self.floor_talk
        } else {
            &mut self.floor_still
        };
        if !voiced || rms < *slot {
            *slot = if rms < *slot {
                rms.max(0.0008)
            } else {
                (*slot * 0.98 + rms * 0.02).clamp(0.0008, 0.03)
            };
        } else {
            *slot = (*slot * 1.004).min(rms).min(0.03);
        }
    }
}

fn merge(a: Cue, b: Cue) -> Cue {
    match (a, b) {
        (Cue::Confirm, _) | (_, Cue::Confirm) => Cue::Confirm,
        (Cue::Restore, _) | (_, Cue::Restore) => Cue::Restore,
        (Cue::Duck, _) | (_, Cue::Duck) => Cue::Duck,
        _ => Cue::None,
    }
}

struct Features {
    rms: f32,
    voiced: bool,
    speech_band: bool,
}

fn features(frame: &[f32]) -> Features {
    let n = frame.len() as f32;
    let rms = (frame.iter().map(|s| s * s).sum::<f32>() / n).sqrt();
    let mut zc = 0usize;
    for w in frame.windows(2) {
        if w[0] == 0.0 || w[1] == 0.0 {
            continue;
        }
        if w[0].signum() != w[1].signum() {
            zc += 1;
        }
    }
    let zcr = zc as f32 / n;
    let (peak, lag) = pitch(frame);
    // Broadband noise and clicks cross zero often and have no pitch.
    let voiced = peak >= 0.38 && (LAG_MIN..=LAG_MAX).contains(&lag) && zcr < 0.28;
    // Speech energy sits mostly under ~4 kHz; a click or hiss does not.
    let mut low = 0.0f32;
    let mut high = 0.0f32;
    // Crude two-band split: even/odd sample differences as a high-pass.
    for (i, s) in frame.iter().enumerate() {
        if i % 2 == 0 {
            low += s * s;
        } else {
            let d = s - frame[i - 1];
            high += d * d;
        }
    }
    let speech_band = low > high * 0.35;
    Features {
        rms,
        voiced,
        speech_band,
    }
}

fn pitch(frame: &[f32]) -> (f32, usize) {
    let mut best = 0.0f32;
    let mut lag_at = 0usize;
    let energy: f32 = frame.iter().map(|s| s * s).sum::<f32>() + 1e-9;
    for lag in LAG_MIN..=LAG_MAX {
        let mut corr = 0.0f32;
        for i in 0..frame.len() - lag {
            corr += frame[i] * frame[i + lag];
        }
        let n = corr / energy;
        if n > best {
            best = n;
            lag_at = lag;
        }
    }
    (best, lag_at)
}

/// Two words, or a short command said on its own.
pub fn words_confirm(text: &str) -> bool {
    let said: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect();
    if said.len() >= 2 {
        return true;
    }
    matches!(
        said.first().map(String::as_str),
        Some("stop" | "wait" | "hold" | "pause" | "halt" | "pip")
    )
}

/// The last second of 16 kHz sound, dumped into the turn when a cut-in fires.
#[derive(Default)]
pub struct Hold {
    samples: VecDeque<f32>,
}

impl Hold {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.samples.extend(samples);
        while self.samples.len() > HOLD {
            self.samples.pop_front();
        }
    }

    pub fn take(&mut self) -> Vec<f32> {
        self.samples.drain(..).collect()
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn samples(&self) -> Vec<f32> {
        self.samples.iter().copied().collect()
    }
}

/// What a conversation's microphone should do while Pip talks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhileSpeaking {
    /// Close the microphone, as Talk with Pip does today.
    Close,
    /// Keep listening with echo cancellation, and cut in on real speech.
    Listen,
}

/// Picks the path. Voice processing that isn't there, or a setting that is
/// off, both fall back to closing the microphone.
pub fn while_speaking(wanted: bool, echo_ready: bool) -> WhileSpeaking {
    if wanted && echo_ready {
        WhileSpeaking::Listen
    } else {
        WhileSpeaking::Close
    }
}

/// Routes captured sound while Talk may overlap Pip's voice.
///
/// After a cut-in, the person's turn keeps going even while playback is still
/// winding down. Without that latch, the next chunk would look like Pip
/// talking again and throw away the words that started the cut-in.
#[derive(Default)]
pub struct Overlap {
    cut_in: bool,
}

impl Overlap {
    pub fn new() -> Self {
        Self::default()
    }

    /// True when this sound should be held for a possible cut-in.
    pub fn hold(&mut self, pip_talking: bool) -> bool {
        if self.cut_in {
            if !pip_talking {
                self.cut_in = false;
            }
            return false;
        }
        pip_talking
    }

    /// The person started talking over Pip. Keep their turn from here.
    pub fn cut_in(&mut self) {
        self.cut_in = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f64, hz: f64, volume: f32) -> Vec<f32> {
        let n = (seconds * f64::from(RATE)) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                (t * hz * std::f64::consts::TAU).sin() as f32 * volume
            })
            .collect()
    }

    /// Voiced speech: a 140 Hz tone with syllable-rate amplitude.
    fn speech(seconds: f64, volume: f32) -> Vec<f32> {
        let n = (seconds * f64::from(RATE)) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let syllable = 0.55 + 0.45 * (t * 4.0 * std::f64::consts::TAU).sin();
                let f0 = (t * 140.0 * std::f64::consts::TAU).sin();
                let f1 = 0.4 * (t * 280.0 * std::f64::consts::TAU).sin();
                ((f0 + f1) * syllable) as f32 * volume
            })
            .collect()
    }

    fn hush(seconds: f64) -> Vec<f32> {
        vec![0.0; (seconds * f64::from(RATE)) as usize]
    }

    fn noise(seconds: f64, volume: f32) -> Vec<f32> {
        let n = (seconds * f64::from(RATE)) as usize;
        (0..n)
            .map(|i| {
                let x = ((i * 1103515245 + 12345) % 1000) as f32 / 500.0 - 1.0;
                x * volume
            })
            .collect()
    }

    fn click() -> Vec<f32> {
        let mut s = hush(0.05);
        s.extend(std::iter::repeat_n(0.6, 8));
        s.extend(hush(0.2));
        s
    }

    fn feed(d: &mut Detector, samples: &[f32]) -> Cue {
        let mut last = Cue::None;
        for chunk in samples.chunks(FRAME) {
            last = merge(last, d.push(chunk));
        }
        last
    }

    #[test]
    fn a_cough_click_music_or_far_voice_does_not_cut_in() {
        let mut d = Detector::with_sensitivity(Sensitivity::Low);
        d.set_pip_talking(true);
        assert_eq!(feed(&mut d, &hush(0.3)), Cue::None);
        // Cough: short broadband burst.
        let cough = feed(&mut d, &noise(0.12, 0.35));
        assert_ne!(cough, Cue::Confirm);
        feed(&mut d, &hush(0.4));
        d.reset();
        d.set_pip_talking(true);
        assert_ne!(feed(&mut d, &click()), Cue::Confirm);
        d.reset();
        d.set_pip_talking(true);
        // Music: a steady chord, not syllables.
        let mut music = tone(1.0, 440.0, 0.18);
        for (a, b) in music.iter_mut().zip(tone(1.0, 554.0, 0.12)) {
            *a += b;
        }
        assert_ne!(feed(&mut d, &music), Cue::Confirm);
        d.reset();
        d.set_pip_talking(true);
        // Far voice: voiced, but quiet.
        assert_ne!(feed(&mut d, &speech(0.8, 0.012)), Cue::Confirm);
        // Quiet leftover of a cancelled voice.
        d.reset();
        d.set_pip_talking(true);
        assert_ne!(feed(&mut d, &tone(0.5, 180.0, 0.008)), Cue::Confirm);
    }

    #[test]
    fn confirmed_speech_ducks_then_cuts_in() {
        let mut d = Detector::with_sensitivity(Sensitivity::Normal);
        d.set_pip_talking(true);
        feed(&mut d, &hush(0.2));
        let first = feed(&mut d, &speech(0.08, 0.2));
        assert_eq!(first, Cue::Duck);
        assert!(d.ducking());
        let later = feed(&mut d, &speech(0.7, 0.2));
        assert_eq!(later, Cue::Confirm);
        assert_eq!(feed(&mut d, &speech(0.3, 0.2)), Cue::None, "only once");
        d.reset();
        d.set_pip_talking(true);
        assert_eq!(feed(&mut d, &speech(0.08, 0.2)), Cue::Duck);
        assert_eq!(feed(&mut d, &speech(0.7, 0.2)), Cue::Confirm);
    }

    #[test]
    fn a_false_alarm_restores_after_about_a_second() {
        let mut d = Detector::with_sensitivity(Sensitivity::Low);
        d.set_pip_talking(true);
        feed(&mut d, &hush(0.2));
        assert_eq!(feed(&mut d, &speech(0.08, 0.22)), Cue::Duck);
        // Too short to confirm, then quiet.
        let cue = feed(&mut d, &hush(1.1));
        assert_eq!(cue, Cue::Restore);
        assert!(!d.ducking());
        assert!(!d.fired);
    }

    #[test]
    fn two_words_or_a_short_command_confirm() {
        assert!(words_confirm("wait a second"));
        assert!(words_confirm("hold on"));
        assert!(words_confirm("Stop."));
        assert!(words_confirm("wait"));
        assert!(!words_confirm("uh"));
        assert!(!words_confirm(""));
        let mut d = Detector::with_sensitivity(Sensitivity::Low);
        d.set_pip_talking(true);
        assert_eq!(feed(&mut d, &speech(0.08, 0.2)), Cue::Duck);
        assert_eq!(d.words("stop"), Cue::Confirm);
    }

    #[test]
    fn the_hold_keeps_the_start_of_the_cut_in() {
        let mut h = Hold::new();
        h.push(&hush(0.5));
        h.push(&speech(0.2, 0.2));
        let kept = h.take();
        assert!(kept.len() >= (0.2 * f64::from(RATE)) as usize);
        assert!(kept.iter().any(|s| s.abs() > 0.1));
        assert!(h.take().is_empty());
        h.push(&speech(1.5, 0.1));
        assert_eq!(h.take().len(), HOLD);
    }

    #[test]
    fn without_echo_cancellation_the_microphone_still_closes() {
        assert_eq!(while_speaking(true, true), WhileSpeaking::Listen);
        assert_eq!(while_speaking(true, false), WhileSpeaking::Close);
        assert_eq!(while_speaking(false, true), WhileSpeaking::Close);
        assert_eq!(while_speaking(false, false), WhileSpeaking::Close);
    }

    #[test]
    fn a_cut_in_keeps_the_turn_while_playback_winds_down() {
        let mut o = Overlap::new();
        assert!(o.hold(true), "Pip is talking, so hold");
        o.cut_in();
        assert!(
            !o.hold(true),
            "the cut-in is the person's turn, even if Pip is still stopping"
        );
        assert!(!o.hold(true));
        assert!(!o.hold(false), "playback has stopped");
        assert!(o.hold(true), "the next answer can be held again");
    }

    #[test]
    fn a_gap_between_sentences_is_still_pips_turn() {
        let mut o = Overlap::new();
        assert!(o.hold(true));
        assert!(o.hold(true));
        assert!(
            !o.hold(false),
            "when the answer is over, it is the person's turn"
        );
    }

    #[test]
    fn low_sensitivity_waits_longer_than_high() {
        assert!(Sensitivity::Low.need() > Sensitivity::High.need());
        assert_eq!(Sensitivity::from_name("high"), Sensitivity::High);
        assert_eq!(Sensitivity::from_name("nope"), Sensitivity::Low);
    }
}
