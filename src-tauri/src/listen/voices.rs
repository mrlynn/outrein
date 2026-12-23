//! Who is speaking on the other side of a call: NVIDIA's Nemotron 3
//! Diarization, run by the bundled `outrein-voices` (`src-tauri/voices`).
//!
//! It hears the same sound as the speech model and answers about a second
//! later with who spoke when. Without it a call is still written down, with
//! everyone on it as "Them".

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use super::sound::{Piece, RATE};

const PROGRAM: &str = "outrein-voices";
/// The first start compiles the model for this Mac's graphics chip.
const LOADING: Duration = Duration::from_secs(60);
/// Someone who speaks for less than this isn't a line of their own.
const SHORTEST: f64 = 0.4;
/// The model hears a new voice a little late; the real pause is this near.
const NEAR: f64 = 0.2;
/// How exactly a change of speaker is placed.
const STEP: f64 = 0.02;

/// Beside our own executable, as Tauri bundles it. None when this build was
/// made without it.
pub fn program() -> Option<PathBuf> {
    let path = match std::env::var_os("OUTREIN_VOICES") {
        Some(p) => PathBuf::from(p),
        None => std::env::current_exe().ok()?.parent()?.join(PROGRAM),
    };
    crate::llamaengine::is_real_binary(&path).then_some(path)
}

/// From one moment to another, someone's number.
type Turn = (f64, f64, u8);

/// What the program says about a call so far. Turns that end after `from`
/// replace what it said about them before.
#[derive(Debug, Deserialize)]
struct Said {
    until: f64,
    from: f64,
    turns: Vec<Turn>,
}

#[derive(Debug, Default)]
struct Turns {
    all: Vec<Turn>,
    until: f64,
}

impl Turns {
    fn take(&mut self, said: Said) {
        self.all.retain(|t| t.1 <= said.from);
        self.all.extend(said.turns);
        self.all.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.until = said.until;
    }

    /// Who speaks in a piece, and from when. Changes sit in the quietest
    /// spot near the hand-over, so no word is cut in two.
    fn split(&self, piece: Piece) -> Vec<(Option<u8>, Piece)> {
        let near: Vec<Turn> = self
            .all
            .iter()
            .filter(|t| t.1 > piece.start && t.0 < piece.end)
            .copied()
            .collect();
        // Whoever has the floor keeps it until they stop; a word thrown in
        // meanwhile can't be heard apart from theirs.
        let mut floor: Vec<Turn> = Vec::new();
        for t in near {
            let seen = (t.0.max(piece.start), t.1.min(piece.end), t.2);
            match floor.last_mut() {
                Some(last) if last.2 == t.2 => last.1 = last.1.max(seen.1),
                Some(last) if seen.1 <= last.1 || seen.1 - last.1.max(seen.0) < SHORTEST => {}
                Some(_) => floor.push(seen),
                None => floor.push(seen),
            }
        }
        // A short first turn is as little a line as a short later one.
        if floor.len() > 1 && floor[0].1.min(floor[1].0) - piece.start < SHORTEST {
            floor.remove(0);
        }
        let Some(first) = floor.first() else {
            return vec![(None, piece)];
        };
        let mut out = Vec::new();
        let mut rest = piece;
        let mut speaker = first.2;
        for pair in floor.windows(2) {
            let (a, b) = (pair[0].1.min(pair[1].0), pair[0].1.max(pair[1].0));
            let at = quietest(&rest, a - NEAR, b + NEAR);
            let samples = rest.samples.split_off(at);
            let moment = rest.start + at as f64 / f64::from(RATE);
            let next = Piece {
                start: moment,
                end: rest.end,
                samples,
            };
            rest.end = moment;
            out.push((Some(speaker), std::mem::replace(&mut rest, next)));
            speaker = pair[1].2;
        }
        out.push((Some(speaker), rest));
        out.retain(|(_, p)| !p.samples.is_empty());
        out
    }
}

/// The sample with the least sound around it between two moments.
fn quietest(piece: &Piece, from: f64, to: f64) -> usize {
    let step = (STEP * f64::from(RATE)) as usize;
    let index = |t: f64| (((t - piece.start).max(0.0)) * f64::from(RATE)) as usize;
    let last = piece.samples.len();
    let (from, to) = (index(from).min(last), index(to).min(last));
    (from..=to)
        .step_by(step)
        .map(|at| {
            let around = &piece.samples[at.saturating_sub(step)..(at + step).min(last)];
            let power = around.iter().map(|s| s * s).sum::<f32>() / around.len().max(1) as f32;
            (at, power)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(from, |(at, _)| at)
}

/// Where the sound goes in, on the clock of the call.
pub struct Feed {
    sound: mpsc::UnboundedSender<Vec<f32>>,
    sent: u64,
}

impl Feed {
    /// `at` is when these samples began, in seconds into the call; silence
    /// fills whatever is missing before them.
    pub fn hear(&mut self, samples: &[f32], at: f64) {
        let missing = ((at * f64::from(RATE)).round() as u64).saturating_sub(self.sent);
        // Rounding, not a gap.
        if missing > 160 {
            self.send(vec![0.0; missing as usize]);
        }
        self.send(samples.to_vec());
    }

    fn send(&mut self, samples: Vec<f32>) {
        self.sent += samples.len() as u64;
        let _ = self.sound.send(samples);
    }
}

pub struct Voices {
    said: mpsc::UnboundedReceiver<Said>,
    turns: Turns,
    /// The program is gone, on purpose or not.
    over: bool,
    /// When it last said anything.
    last: Instant,
    /// Ends with this.
    _child: tokio::process::Child,
}

impl Voices {
    pub async fn start(program: &Path, model: &Path) -> Result<(Feed, Self), String> {
        let mut child = tokio::process::Command::new(program)
            .arg(model)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().ok_or("no way in")?;
        let mut lines = BufReader::new(child.stdout.take().ok_or("no way out")?).lines();
        match tokio::time::timeout(LOADING, lines.next_line()).await {
            Ok(Ok(Some(l))) if l.contains("\"ready\"") => {}
            Ok(_) => return Err("it could not load the model".into()),
            Err(_) => return Err("the model took too long to load".into()),
        }
        let (sound, mut queue) = mpsc::unbounded_channel::<Vec<f32>>();
        tokio::spawn(async move {
            while let Some(samples) = queue.recv().await {
                let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                if stdin.write_all(&bytes).await.is_err() {
                    break;
                }
            }
            // Closing its input tells it to settle the rest and leave.
        });
        let (tx, said) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(s) = serde_json::from_str(&line)
                    && tx.send(s).is_err()
                {
                    break;
                }
            }
        });
        let voices = Self {
            said,
            turns: Turns::default(),
            over: false,
            last: Instant::now(),
            _child: child,
        };
        Ok((Feed { sound, sent: 0 }, voices))
    }

    /// Waits for news. True when there will be no more.
    pub async fn next(&mut self) -> bool {
        match self.said.recv().await {
            Some(s) => {
                self.turns.take(s);
                self.last = Instant::now();
            }
            None => self.over = true,
        }
        self.over
    }

    pub fn over(&self) -> bool {
        self.over
    }

    /// Whether a piece that has waited since `since` can be told apart now,
    /// or has waited long enough.
    pub fn knows(&self, piece: &Piece, since: Instant, patience: Duration) -> bool {
        self.over || self.turns.until >= piece.end || since.max(self.last).elapsed() >= patience
    }

    pub fn split(&self, piece: Piece) -> Vec<(Option<u8>, Piece)> {
        self.turns.split(piece)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turns(all: &[Turn]) -> Turns {
        Turns {
            all: all.to_vec(),
            until: 100.0,
        }
    }

    /// Sound everywhere but in the given moments.
    fn piece(start: f64, end: f64, quiet: &[(f64, f64)]) -> Piece {
        let samples = (0..((end - start) * f64::from(RATE)) as usize)
            .map(|i| {
                let t = start + i as f64 / f64::from(RATE);
                let silent = quiet.iter().any(|q| t >= q.0 && t < q.1);
                if silent { 0.0 } else { 0.3 }
            })
            .collect();
        Piece {
            start,
            end,
            samples,
        }
    }

    fn shape(parts: &[(Option<u8>, Piece)]) -> Vec<(Option<u8>, f64, f64)> {
        let tenth = |t: f64| (t * 10.0).round() / 10.0;
        parts
            .iter()
            .map(|(s, p)| (*s, tenth(p.start), tenth(p.end)))
            .collect()
    }

    #[test]
    fn a_piece_is_cut_in_the_pause_where_the_speaker_changes() {
        let t = turns(&[(0.0, 3.6, 1), (3.3, 8.8, 2), (8.5, 12.0, 1)]);
        let parts = t.split(piece(1.0, 12.0, &[(3.45, 3.55), (8.6, 8.7)]));
        assert_eq!(
            shape(&parts),
            [
                (Some(1), 1.0, 3.5),
                (Some(2), 3.5, 8.6),
                (Some(1), 8.6, 12.0)
            ]
        );
        let whole: usize = parts.iter().map(|(_, p)| p.samples.len()).sum();
        assert_eq!(whole, 11 * RATE as usize, "nothing is lost");
    }

    #[test]
    fn a_word_thrown_in_doesnt_break_a_line() {
        let t = turns(&[(0.0, 6.0, 1), (2.0, 3.0, 2), (5.9, 6.2, 3)]);
        assert_eq!(shape(&t.split(piece(0.0, 6.4, &[]))), [(Some(1), 0.0, 6.4)]);
        // The tail of someone's last words isn't a line either.
        let t = turns(&[(0.0, 5.2, 1), (5.1, 9.0, 2)]);
        assert_eq!(shape(&t.split(piece(5.0, 9.0, &[]))), [(Some(2), 5.0, 9.0)]);
    }

    #[test]
    fn nobody_known_is_nobody_named() {
        let t = turns(&[(0.0, 2.0, 1)]);
        assert_eq!(shape(&t.split(piece(3.0, 5.0, &[]))), [(None, 3.0, 5.0)]);
    }

    #[test]
    fn later_word_replaces_what_was_still_open() {
        let mut t = Turns::default();
        let say = |raw: &str| serde_json::from_str::<Said>(raw).unwrap();
        t.take(say(
            r#"{"until":40.0,"from":10.0,"turns":[[2.0,9.0,1],[9.5,20.0,2]]}"#,
        ));
        t.take(say(r#"{"until":50.0,"from":20.0,"turns":[[19.0,30.0,3]]}"#));
        assert_eq!(t.all, [(2.0, 9.0, 1), (9.5, 20.0, 2), (19.0, 30.0, 3)]);
        t.take(say(r#"{"until":51.0,"from":21.0,"turns":[[22.0,31.0,1]]}"#));
        assert_eq!(t.all.last(), Some(&(22.0, 31.0, 1)));
        assert_eq!((t.all.len(), t.until), (3, 51.0));
    }

    #[cfg(unix)]
    fn script(body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("voices-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn gives_the_program_the_sound_and_reads_the_turns() {
        // Answers with how many bytes it got, as a length of time.
        let fake = script(
            r#"echo '{"ready":true}'
n=$(wc -c | tr -d ' ')
echo "{\"until\":$((n / 64000)),\"from\":0,\"turns\":[[0,2,1]]}""#,
        );
        let (mut feed, mut voices) = Voices::start(&fake, Path::new("m")).await.unwrap();
        feed.hear(&vec![0.1; RATE as usize], 0.0);
        // A second is missing.
        feed.hear(&vec![0.1; RATE as usize], 2.0);
        drop(feed);
        assert!(!voices.next().await);
        assert_eq!(voices.turns.until, 3.0);
        let now = Instant::now();
        let wait = Duration::from_secs(60);
        assert!(voices.knows(&piece(1.0, 2.0, &[]), now, wait));
        assert!(!voices.knows(&piece(1.0, 4.0, &[]), now, wait));
        assert!(voices.next().await, "it has left");
        assert!(voices.knows(&piece(1.0, 4.0, &[]), now, wait));
        std::fs::remove_file(&fake).unwrap();
        let bad = script("exit 1");
        assert!(Voices::start(&bad, Path::new("m")).await.is_err());
        std::fs::remove_file(&bad).unwrap();
    }
}
