//! Deterministic presentation clock: event bursts never restart an animation.
use super::pip::State;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gesture {
    Wake,
    Nod,
    Done,
}

#[derive(Clone, Default)]
pub(super) struct Motion {
    pub timings: Timings,
    state: State,
    since: Duration,
    pending: Option<(State, Duration)>,
    gesture: Option<(Gesture, Duration)>,
    last_nod: Option<Duration>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Timings {
    pub cycles_ms: [u64; 7],
}
impl Default for Timings {
    fn default() -> Self {
        Self {
            cycles_ms: [4400, 1400, 1600, 640, 600, 480, 840],
        }
    }
}
impl Timings {
    pub fn load(path: &std::path::Path) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind};
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let value: Self = serde_json::from_slice(&bytes).map_err(|e| {
            Error::new(
                ErrorKind::InvalidData,
                format!(
                    "Invalid Pip timings at {}: {e}. Use --pip-default-timings to bypass.",
                    path.display()
                ),
            )
        })?;
        if !value.valid() {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "Pip timing values must be 100–10000 ms. Use --pip-default-timings to bypass.",
            ));
        }
        Ok(value)
    }

    pub fn valid(&self) -> bool {
        self.cycles_ms.iter().all(|v| (100..=10000).contains(v))
    }
}

pub(super) struct TimingPaths {
    pub global: std::path::PathBuf,
    pub workspace: std::path::PathBuf,
}
impl TimingPaths {
    pub fn new(data: &std::path::Path, workspace: &std::path::Path) -> Self {
        Self {
            global: data.join("pip-timings.json"),
            workspace: workspace.join("outrein-pip-timings.json"),
        }
    }
    pub fn resolve(&self) -> std::io::Result<(Timings, &'static str, Option<std::path::PathBuf>)> {
        if self.workspace.try_exists()? {
            Ok((
                Timings::load(&self.workspace)?,
                "workspace",
                Some(self.workspace.clone()),
            ))
        } else if self.global.try_exists()? {
            Ok((
                Timings::load(&self.global)?,
                "global",
                Some(self.global.clone()),
            ))
        } else {
            Ok((Timings::default(), "defaults", None))
        }
    }
    pub fn load(&self, local: bool) -> std::io::Result<Timings> {
        if local && self.workspace.try_exists()? {
            Timings::load(&self.workspace)
        } else {
            Timings::load(&self.global)
        }
    }
    pub fn path(&self, local: bool) -> &std::path::Path {
        if local { &self.workspace } else { &self.global }
    }
}

impl Motion {
    fn column(&self, state: State, elapsed: Duration) -> usize {
        let native = [4400.0, 1400.0, 1600.0, 640.0][state.row()];
        state.column(
            elapsed.mul_f64(native / self.timings.cycles_ms[state.row()] as f64),
            false,
        )
    }
    pub fn gesture(&mut self, gesture: Gesture, now: Duration) {
        if gesture == Gesture::Nod {
            if self.gesture.is_some()
                || self
                    .last_nod
                    .is_some_and(|last| now.saturating_sub(last) < Duration::from_millis(1200))
            {
                return;
            }
            self.last_nod = Some(now);
        }
        self.gesture = Some((gesture, now));
    }

    pub fn frame(&mut self, requested: State, now: Duration, still: bool) -> usize {
        if still {
            self.state = requested;
            self.pending = None;
            self.gesture = None;
            return requested.row() * 4;
        }
        if requested != self.state {
            let busy = |s| matches!(s, State::Thinking | State::Working);
            let ready = if busy(requested) && busy(self.state) {
                let (_, since) = self.pending.get_or_insert((requested, now));
                now.saturating_sub(*since) >= Duration::from_millis(240)
            } else {
                true
            };
            if ready {
                let phase = self.column(self.state, now.saturating_sub(self.since));
                if self.state == State::Idle
                    && busy(requested)
                    && !self
                        .gesture
                        .is_some_and(|(g, _)| matches!(g, Gesture::Nod | Gesture::Wake))
                {
                    self.gesture(Gesture::Wake, now);
                }
                self.state = requested;
                // Carry the pose into the new cycle instead of snapping to frame zero.
                let step = if requested == State::Idle {
                    0
                } else {
                    self.timings.cycles_ms[requested.row()] / 4
                };
                self.since = now.saturating_sub(Duration::from_millis(phase as u64 * step));
                self.pending = None;
            }
        } else {
            self.pending = None;
        }
        if requested == State::Listening
            || (requested == State::Idle && self.gesture.is_some_and(|(g, _)| g != Gesture::Done))
        {
            self.gesture = None;
        }
        if let Some((gesture, since)) = self.gesture {
            let elapsed = now.saturating_sub(since).as_millis();
            let (row, step) = match gesture {
                Gesture::Wake => (7, self.timings.cycles_ms[4] as u128 / 4),
                Gesture::Nod => (1, self.timings.cycles_ms[5] as u128 / 4),
                Gesture::Done => (4, self.timings.cycles_ms[6] as u128 / 4),
            };
            if elapsed < step * 4 {
                return row * 4 + (elapsed / step) as usize;
            }
            self.gesture = None;
            self.since = now;
        }
        self.state.row() * 4 + self.column(self.state, now.saturating_sub(self.since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    #[test]
    fn workspace_overrides_global_and_missing_workspace_inherits() {
        let dir = std::env::temp_dir().join(format!("pip-scope-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let paths = TimingPaths::new(&dir, &dir.join("project"));
        let mut global = Timings::default();
        global.cycles_ms[0] = 1100;
        std::fs::write(&paths.global, serde_json::to_vec(&global).unwrap()).unwrap();
        assert_eq!(paths.load(true).unwrap().cycles_ms[0], 1100);
        global.cycles_ms[0] = 2200;
        std::fs::write(&paths.workspace, serde_json::to_vec(&global).unwrap()).unwrap();
        assert_eq!(paths.load(true).unwrap().cycles_ms[0], 2200);
        assert_eq!(paths.load(false).unwrap().cycles_ms[0], 1100);
        std::fs::write(&paths.workspace, "bad").unwrap();
        assert!(paths.load(true).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn saved_timings_validate_and_missing_files_use_defaults() {
        let dir = std::env::temp_dir().join(format!("pip-timings-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("timings.json");
        assert_eq!(
            Timings::load(&path).unwrap().cycles_ms,
            Timings::default().cycles_ms
        );
        let mut timings = Timings::default();
        timings.cycles_ms[0] = 1200;
        std::fs::write(&path, serde_json::to_vec(&timings).unwrap()).unwrap();
        assert_eq!(Timings::load(&path).unwrap().cycles_ms[0], 1200);
        std::fs::write(&path, "{bad").unwrap();
        assert!(
            Timings::load(&path)
                .unwrap_err()
                .to_string()
                .contains("--pip-default-timings")
        );
        timings.cycles_ms[0] = 0;
        std::fs::write(&path, serde_json::to_vec(&timings).unwrap()).unwrap();
        assert!(Timings::load(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn tool_bursts_do_not_restart_cycles_or_flash_states() {
        let mut m = Motion::default();
        assert_eq!(m.frame(State::Working, ms(0), false), 28);
        assert_eq!(m.frame(State::Working, ms(450), false), 31);
        assert_eq!(m.frame(State::Working, ms(600), false), 12);
        assert_eq!(m.frame(State::Thinking, ms(650), false), 12);
        assert_eq!(m.frame(State::Working, ms(700), false), 12);
        assert_eq!(m.frame(State::Thinking, ms(800), false), 13);
        assert_eq!(m.frame(State::Thinking, ms(1039), false), 14);
        // Change only after a stable request; preserve the current pose.
        assert_eq!(m.frame(State::Thinking, ms(1040), false), 10);
        assert_eq!(m.frame(State::Thinking, ms(1100), false), 10);
    }
    #[test]
    fn gestures_are_bounded_and_approval_and_reduced_motion_interrupt() {
        let mut m = Motion::default();
        m.frame(State::Working, ms(0), false);
        m.frame(State::Working, ms(600), false);
        m.gesture(Gesture::Nod, ms(700));
        assert_eq!(m.frame(State::Working, ms(820), false), 5);
        m.gesture(Gesture::Nod, ms(830));
        assert_eq!(m.frame(State::Working, ms(940), false), 6);
        assert_eq!(m.frame(State::Listening, ms(950), false) / 4, 1);
        assert!(m.gesture.is_none());
        m.gesture(Gesture::Done, ms(1000));
        assert_eq!(m.frame(State::Idle, ms(1210), false), 17);
        assert_eq!(m.frame(State::Idle, ms(1840), false), 0);
        m.gesture(Gesture::Done, ms(2000));
        assert_eq!(m.frame(State::Thinking, ms(2010), true), 8);
        assert!(m.gesture.is_none());
    }
}
