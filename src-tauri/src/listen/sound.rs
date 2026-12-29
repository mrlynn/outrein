//! Plain sound work, with no Mac in it: resampling to the 16 kHz mono the
//! speech model wants, cutting speech at pauses, and WAV files.

use std::collections::VecDeque;

/// What speech models take.
pub const RATE: u32 = 16_000;

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Zero crossings of the filter on each side: enough to keep hiss from
/// folding back into speech, cheap enough to run all call long.
const LOBES: usize = 12;

/// Turns mono sound at any rate into 16 kHz, a piece at a time.
pub struct Resampler {
    /// Output steps and input steps per cycle: 48 kHz is 1 and 3.
    up: usize,
    down: usize,
    /// One filter per position between two input samples.
    phases: Vec<Vec<f32>>,
    held: Vec<f32>,
    /// Where the next output sits, in 1/up of an input sample from `held[0]`.
    next: usize,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(1);
        let g = gcd(rate, RATE);
        let (up, down) = ((RATE / g) as usize, (rate / g) as usize);
        // Cut just below the lower of the two rates' limits.
        let cutoff = (f64::from(RATE) / f64::from(rate)).min(1.0) * 0.94;
        let half = (LOBES as f64 / cutoff).ceil() as usize;
        let phases = (0..up)
            .map(|p| {
                let frac = p as f64 / up as f64;
                let taps: Vec<f64> = (0..2 * half)
                    .map(|i| {
                        let x = i as f64 - (half as f64 - 1.0) - frac;
                        let sinc = if x.abs() < 1e-9 {
                            1.0
                        } else {
                            let a = std::f64::consts::PI * x * cutoff;
                            a.sin() / a
                        };
                        let w = (std::f64::consts::PI * x / (2.0 * half as f64)).cos();
                        sinc * w * w
                    })
                    .collect();
                let sum: f64 = taps.iter().sum();
                taps.iter().map(|t| (t / sum) as f32).collect()
            })
            .collect();
        Self {
            up,
            down,
            phases,
            // Silence before the start, so output 0 lines up with input 0.
            held: vec![0.0; half - 1],
            next: 0,
        }
    }

    pub fn push(&mut self, input: &[f32]) -> Vec<f32> {
        self.held.extend_from_slice(input);
        let width = self.phases[0].len();
        let mut out = Vec::with_capacity(input.len() * self.up / self.down + 1);
        while self.next / self.up + width <= self.held.len() {
            let at = self.next / self.up;
            let taps = &self.phases[self.next % self.up];
            out.push(
                self.held[at..at + width]
                    .iter()
                    .zip(taps)
                    .map(|(s, t)| s * t)
                    .sum(),
            );
            self.next += self.down;
        }
        let used = (self.next / self.up).min(self.held.len());
        self.held.drain(..used);
        self.next -= used * self.up;
        out
    }
}

/// 20 ms at 16 kHz.
const FRAME: usize = 320;
const FRAME_SECONDS: f64 = FRAME as f64 / RATE as f64;
/// Kept from before speech starts, so the first consonant survives.
const LEAD: usize = 12;
/// A pause this long ends a piece.
const PAUSE: usize = 32;
/// Speech frames needed before it counts as somebody talking.
const MIN_SPEECH: usize = 10;
/// Someone who never pauses is cut here, at the quietest recent moment.
const MAX_FRAMES: usize = 15 * 50;
const LOOK_BACK: usize = 3 * 50;
/// Quieter than this is never speech (about -56 dBFS).
const QUIETEST: f32 = 0.0016;

/// One stretch of talking, with its place in the call.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub start: f64,
    pub end: f64,
    pub samples: Vec<f32>,
}

/// Cuts 16 kHz sound into pieces at the pauses. The model returns no times,
/// so where a piece starts is the only time a line has.
pub struct Cutter {
    /// When `partial[0]` was heard.
    clock: f64,
    partial: Vec<f32>,
    lead: VecDeque<Vec<f32>>,
    open: Option<Open>,
    /// The room's own noise, followed slowly.
    floor: f32,
}

struct Open {
    start: f64,
    samples: Vec<f32>,
    levels: Vec<f32>,
    speech: usize,
    quiet: usize,
}

impl Cutter {
    pub fn new(start: f64) -> Self {
        Self {
            clock: start,
            partial: Vec::new(),
            lead: VecDeque::new(),
            open: None,
            floor: QUIETEST,
        }
    }

    /// How far into the call this side has been heard.
    pub fn clock(&self) -> f64 {
        self.clock + self.partial.len() as f64 / f64::from(RATE)
    }

    /// Someone is talking, or was a moment ago.
    pub fn hears(&self) -> bool {
        self.open.is_some()
    }

    /// Everything before this moment has been handed out.
    pub fn settled(&self) -> f64 {
        self.open.as_ref().map_or(self.clock, |o| o.start)
    }

    /// The sound stopped and picked up again later, at `at`.
    pub fn jump(&mut self, at: f64) -> Option<Piece> {
        let last = self.finish();
        self.clock = at.max(self.clock);
        last
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<Piece> {
        self.partial.extend_from_slice(samples);
        let mut out = Vec::new();
        let whole = self.partial.len() / FRAME * FRAME;
        let frames: Vec<f32> = self.partial.drain(..whole).collect();
        for frame in frames.as_chunks::<FRAME>().0 {
            out.extend(self.frame(frame));
        }
        out
    }

    /// Hands out whatever is still open.
    pub fn finish(&mut self) -> Option<Piece> {
        self.clock = self.clock();
        self.partial.clear();
        self.lead.clear();
        self.open.take().and_then(Open::close)
    }

    fn frame(&mut self, frame: &[f32]) -> Option<Piece> {
        let level = (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt();
        // Down at once, up about 3 dB a second, never so high that it eats speech.
        self.floor = if level < self.floor {
            level.max(QUIETEST / 4.0)
        } else {
            (self.floor * 1.007).min(level).min(0.02)
        };
        let loud = level > (self.floor * 3.0).max(QUIETEST);
        self.clock += FRAME_SECONDS;

        let Some(open) = self.open.as_mut() else {
            self.lead.push_back(frame.to_vec());
            if self.lead.len() > LEAD {
                self.lead.pop_front();
            }
            if loud {
                let samples: Vec<f32> = self.lead.drain(..).flatten().collect();
                let frames = samples.len() / FRAME;
                self.open = Some(Open {
                    start: self.clock - frames as f64 * FRAME_SECONDS,
                    samples,
                    levels: vec![level; frames],
                    speech: 1,
                    quiet: 0,
                });
            }
            return None;
        };
        open.samples.extend_from_slice(frame);
        open.levels.push(level);
        if loud {
            open.speech += 1;
            open.quiet = 0;
        } else {
            open.quiet += 1;
        }
        if open.quiet >= PAUSE {
            return self.open.take().and_then(Open::close);
        }
        if open.levels.len() >= MAX_FRAMES {
            let mut first = self.open.take()?;
            let from = first.levels.len() - LOOK_BACK;
            let cut = (from..first.levels.len())
                .min_by(|a, b| first.levels[*a].total_cmp(&first.levels[*b]))?;
            let samples = first.samples.split_off(cut * FRAME);
            let levels = first.levels.split_off(cut);
            self.open = Some(Open {
                start: first.start + cut as f64 * FRAME_SECONDS,
                samples,
                speech: levels.iter().filter(|l| **l > QUIETEST).count(),
                quiet: 0,
                levels,
            });
            first.quiet = 0;
            return first.close();
        }
        None
    }
}

impl Open {
    fn close(mut self) -> Option<Piece> {
        if self.speech < MIN_SPEECH {
            return None;
        }
        // Keep a little of the pause; the model likes an ending.
        let extra = self.quiet.saturating_sub(LEAD) * FRAME;
        self.samples.truncate(self.samples.len() - extra);
        Some(Piece {
            start: self.start,
            end: self.start + self.samples.len() as f64 / f64::from(RATE),
            samples: self.samples,
        })
    }
}

/// How loud this is, 0 to 1, on a scale that looks right on a meter:
/// -60 dB is empty and -10 dB is full.
pub fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let level = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    ((20.0 * level.max(1e-6).log10() + 60.0) / 50.0).clamp(0.0, 1.0)
}

/// A 16-bit mono WAV file.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let mut out = wav_header(samples.len());
    out.extend(pcm(samples));
    out
}

pub fn pcm(samples: &[f32]) -> impl Iterator<Item = u8> + '_ {
    samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
}

pub fn wav_header(samples: usize) -> Vec<u8> {
    let bytes = u32::try_from(samples.saturating_mul(2))
        .unwrap_or(u32::MAX)
        .min(u32::MAX - 36);
    let mut out = Vec::with_capacity(44);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out
}

/// Reads a 16-bit or 32-bit float WAV file as mono, with its rate.
pub fn read_wav(bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
    let bad = || "that isn't a WAV file this can read (16-bit or 32-bit float)".to_string();
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut format = None;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let size = u32_at(bytes, at + 4) as usize;
        let body = &bytes[at + 8..bytes.len().min((at + 8).saturating_add(size))];
        match &bytes[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                let mut kind = u16_at(body, 0);
                // "Extensible" keeps the real kind further in.
                if kind == 0xFFFE && body.len() >= 26 {
                    kind = u16_at(body, 24);
                }
                format = Some((kind, u16_at(body, 2), u32_at(body, 4), u16_at(body, 14)));
            }
            b"data" => {
                let (kind, channels, rate, bits) = format.ok_or_else(bad)?;
                let samples: Vec<f32> = match (kind, bits) {
                    (1, 16) => body
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0)
                        .collect(),
                    (3, 32) => body
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b))
                        .collect(),
                    _ => return Err(bad()),
                };
                if rate == 0 || channels == 0 {
                    return Err(bad());
                }
                return Ok((rate, mono(&samples, usize::from(channels))));
            }
            _ => {}
        }
        at = at.saturating_add(8 + size + size % 2);
    }
    Err(bad())
}

/// Averages interleaved channels. Only the first two: an audio interface has
/// a microphone on one of its many inputs and silence on the rest.
pub fn mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks_exact(channels)
        .map(|f| (f[0] + f[1]) / 2.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, seconds: f64, volume: f32) -> Vec<f32> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                (t * hz * std::f64::consts::TAU).sin() as f32 * volume
            })
            .collect()
    }

    fn level(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn resampling_keeps_speech_and_drops_what_would_fold_back() {
        for rate in [16_000, 24_000, 44_100, 48_000, 8_000] {
            let out = Resampler::new(rate).push(&tone(rate, 440.0, 1.0, 0.5));
            assert!(
                (15_800..=16_000).contains(&out.len()),
                "{rate}: {}",
                out.len()
            );
            let mid = &out[2_000..14_000];
            assert!((loudness(mid) - 1.0).abs() < 0.2);
            assert!((level(mid) - 0.3535).abs() < 0.01, "{rate}: {}", level(mid));
        }
        // 12 kHz can't exist at 16 kHz; left in, it would sound like 4 kHz.
        let out = Resampler::new(48_000).push(&tone(48_000, 12_000.0, 1.0, 0.5));
        assert!(level(&out[2_000..14_000]) < 0.003);
    }

    #[test]
    fn resampling_in_small_pieces_is_the_same_as_all_at_once() {
        let input = tone(44_100, 300.0, 0.5, 0.4);
        let whole = Resampler::new(44_100).push(&input);
        let mut r = Resampler::new(44_100);
        let pieces: Vec<f32> = input.chunks(441).flat_map(|c| r.push(c)).collect();
        assert_eq!(whole, pieces);
    }

    fn silence(seconds: f64) -> Vec<f32> {
        vec![0.0; (seconds * f64::from(RATE)) as usize]
    }

    #[test]
    fn cuts_at_pauses_and_says_when() {
        let mut c = Cutter::new(0.0);
        let sound = [
            silence(1.0),
            tone(RATE, 200.0, 2.0, 0.2),
            silence(0.3),
            tone(RATE, 200.0, 1.0, 0.2),
            silence(2.0),
            tone(RATE, 200.0, 1.0, 0.2),
        ]
        .concat();
        let mut pieces = Vec::new();
        for chunk in sound.chunks(777) {
            pieces.extend(c.push(chunk));
        }
        assert_eq!(pieces.len(), 1, "the short pause doesn't cut");
        assert!((pieces[0].start - 0.78).abs() < 0.05, "{}", pieces[0].start);
        assert!((pieces[0].end - 4.54).abs() < 0.05, "{}", pieces[0].end);
        assert!((c.settled() - 6.08).abs() < 0.05, "{}", c.settled());
        let last = c.finish().unwrap();
        assert!((last.end - 7.3).abs() < 0.05, "{}", last.end);
    }

    #[test]
    fn clicks_and_room_noise_are_not_speech() {
        let mut c = Cutter::new(0.0);
        let mut pieces = c.push(&silence(1.0));
        pieces.extend(c.push(&tone(RATE, 900.0, 0.06, 0.5)));
        pieces.extend(c.push(&silence(1.0)));
        // A steady hum opens a piece at most once, then becomes the floor.
        pieces.extend(c.push(&tone(RATE, 120.0, 60.0, 0.004)));
        pieces.extend(c.finish());
        assert!(pieces.len() <= 1, "{}", pieces.len());
        let long = c.push(&tone(RATE, 120.0, 30.0, 0.004));
        assert!(long.is_empty());
    }

    #[test]
    fn someone_who_never_pauses_is_cut_without_losing_sound() {
        let mut c = Cutter::new(0.0);
        // Words: 0.4 s loud, 0.1 s softer.
        let word = [tone(RATE, 200.0, 0.4, 0.2), tone(RATE, 200.0, 0.1, 0.03)].concat();
        let sound: Vec<f32> = (0..80).flat_map(|_| word.clone()).collect();
        let mut pieces = c.push(&sound);
        pieces.extend(c.finish());
        assert!(pieces.len() >= 3);
        for pair in pieces.windows(2) {
            assert!((pair[0].end - pair[1].start).abs() < 0.001);
            assert!(pair[0].end - pair[0].start <= 15.01);
        }
        let total: usize = pieces.iter().map(|p| p.samples.len()).sum();
        assert_eq!(total, sound.len());
    }

    #[test]
    fn a_gap_in_the_sound_moves_the_clock() {
        let mut c = Cutter::new(0.0);
        c.push(&tone(RATE, 200.0, 1.0, 0.2));
        assert!(c.jump(10.0).is_some());
        c.push(&tone(RATE, 200.0, 1.0, 0.2));
        assert!((c.finish().unwrap().start - 10.0).abs() < 0.05);
    }

    #[test]
    fn wav_files_round_trip() {
        let s = tone(RATE, 440.0, 0.1, 0.5);
        let (rate, back) = read_wav(&wav(&s)).unwrap();
        assert_eq!(rate, RATE);
        assert_eq!(back.len(), s.len());
        assert!(s.iter().zip(&back).all(|(a, b)| (a - b).abs() < 0.001));
        assert!(read_wav(b"RIFF").is_err());
        assert!(read_wav(b"RIFF\0\0\0\0WAVEdata\xff\xff\xff\xff").is_err());
        assert_eq!(mono(&[1.0, 0.0, 9.0, 0.5, 0.5, 9.0], 3), vec![0.5, 0.5]);
    }
}
