//! Voice cut-in, with no Mac and no microphone in it: whether the person has
//! started talking over Pip, and the sound from just before that so the first
//! word is not lost.
//!
//! The detector stays quiet through a cough, a door, and leftover echo of
//! Pip's own voice. It only fires after a short stretch of real speech.

use std::collections::VecDeque;

use super::sound::RATE;

/// 20 ms at 16 kHz, the same frames the pause cutter uses.
const FRAME: usize = 320;
/// Speech this long counts as a cut-in: about 160 ms, so playback can stop
/// inside 200 ms once the rest of the path is included.
const NEED: usize = 8;
/// Quieter than this is never a cut-in (about -34 dBFS). After echo
/// cancellation, leftover of Pip's voice sits well below it; a person at the
/// Mac does not.
const LOUD: f32 = 0.02;
/// Kept from before the cut-in, so the first consonant survives.
const HOLD: usize = RATE as usize; // 1 second

/// Hears a cut-in in 16 kHz mono sound.
#[derive(Default)]
pub struct Detector {
    partial: Vec<f32>,
    voiced: usize,
    fired: bool,
}

impl Detector {
    pub fn new() -> Self {
        Self::default()
    }

    /// After Pip stops, or a cut-in has already been taken.
    pub fn reset(&mut self) {
        self.partial.clear();
        self.voiced = 0;
        self.fired = false;
    }

    /// True once, when this stretch of sound is someone talking over Pip.
    pub fn push(&mut self, samples: &[f32]) -> bool {
        if self.fired {
            return false;
        }
        self.partial.extend_from_slice(samples);
        let whole = self.partial.len() / FRAME * FRAME;
        let frames: Vec<f32> = self.partial.drain(..whole).collect();
        for frame in frames.as_chunks::<FRAME>().0 {
            let level = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
            if level >= LOUD {
                self.voiced += 1;
                if self.voiced >= NEED {
                    self.fired = true;
                    self.partial.clear();
                    return true;
                }
            } else {
                self.voiced = 0;
            }
        }
        false
    }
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

    fn tone(seconds: f64, volume: f32) -> Vec<f32> {
        let n = (seconds * f64::from(RATE)) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                (t * 220.0 * std::f64::consts::TAU).sin() as f32 * volume
            })
            .collect()
    }

    fn hush(seconds: f64) -> Vec<f32> {
        vec![0.0; (seconds * f64::from(RATE)) as usize]
    }

    #[test]
    fn a_cough_or_leftover_echo_does_not_cut_in() {
        let mut d = Detector::new();
        assert!(!d.push(&hush(0.4)));
        // A short loud burst, like a cough: 80 ms.
        assert!(!d.push(&tone(0.08, 0.3)));
        assert!(!d.push(&hush(0.3)));
        // Quiet leftover of a cancelled voice, even for a long time.
        assert!(!d.push(&tone(0.5, 0.008)));
        assert!(!d.fired);
    }

    #[test]
    fn real_speech_cuts_in_once() {
        let mut d = Detector::new();
        assert!(!d.push(&hush(0.1)));
        assert!(d.push(&tone(0.2, 0.15)));
        assert!(!d.push(&tone(0.3, 0.15)), "only the first moment fires");
        d.reset();
        assert!(d.push(&tone(0.2, 0.15)));
    }

    #[test]
    fn the_hold_keeps_the_start_of_the_cut_in() {
        let mut h = Hold::new();
        h.push(&hush(0.5));
        h.push(&tone(0.2, 0.2));
        let kept = h.take();
        assert!(kept.len() >= (0.2 * f64::from(RATE)) as usize);
        assert!(kept.iter().any(|s| s.abs() > 0.1));
        assert!(h.take().is_empty());
        h.push(&tone(1.5, 0.1));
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
        // The frontend keeps pip_talking true across the queued sentences.
        assert!(o.hold(true));
        assert!(
            !o.hold(false),
            "when the answer is over, it is the person's turn"
        );
    }
}
