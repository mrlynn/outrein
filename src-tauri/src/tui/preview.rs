//! Offline preview using the production renderer and motion controller.
use super::{
    motion::{Gesture, TimingPaths, Timings},
    pip::{Mode, Pip, State},
    screen::Terminal,
};
use crossterm::{
    cursor::{Hide, MoveTo},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    queue,
    style::Print,
    terminal::{self, BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate},
};
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};

pub(super) fn run(mode: Mode, still: bool, defaults: bool, paths: TimingPaths) -> io::Result<()> {
    let sprite_mode = if matches!(mode, Mode::Text | Mode::Off) {
        Mode::Auto
    } else {
        mode
    };
    let mut pip = Pip::new(sprite_mode, still);
    let mut companion = Pip::new(Mode::Text, still);
    let mut side_by_side = true;
    let mut clock = PreviewClock::default();
    let mut last_tick = Instant::now();
    let mut demo = Some(Duration::ZERO);
    let mut last_phase = None;
    let _terminal = Terminal::enter(pip.cleanup())?;
    let mut local = paths.workspace.try_exists()?;
    let mut timings = if defaults {
        Timings::default()
    } else {
        paths.load(local)?
    };
    let mut timing_selected = 0;
    let timing_names = [
        "idle",
        "listening",
        "thinking",
        "working",
        "wake",
        "nod",
        "done",
    ];
    let mut selected = 0;
    let states = [
        State::Idle,
        State::Thinking,
        State::Working,
        State::Listening,
    ];
    let mut text = mode == Mode::Text;
    let mut still = still;
    let mut dirty = true;
    let mut notice = "Ready";
    loop {
        let timing_path = paths.path(local).to_path_buf();
        let now = Instant::now();
        clock.advance(now.duration_since(last_tick));
        last_tick = now;
        pip.set_timings(&timings);
        companion.set_timings(&timings);
        pip.set_preview_time(clock.time);
        companion.set_preview_time(clock.time);
        if let Some(started) = demo {
            let phase = demo_phase(clock.time.saturating_sub(started));
            if last_phase != Some(phase) {
                let (state, label, gesture) = DEMO[phase];
                selected = state;
                notice = label;
                if let Some(gesture) = gesture {
                    pip.gesture(gesture);
                    companion.gesture(gesture);
                }
                last_phase = Some(phase);
            }
        }
        let (cols, rows) = terminal::size()?;
        let mut frame = Vec::new();
        queue!(frame, BeginSynchronizedUpdate, Hide)?;
        if dirty {
            pip.hide(&mut frame)?;
            companion.hide(&mut frame)?;
            queue!(frame, Clear(ClearType::All))?;
        }
        let lines = [
            "Outrein · Pip preview · no model",
            "a demo on/off · b side-by-side · Tab sprite/text",
            "1–4/←→ state · w/n/d gestures · r motion · q quit",
            "Space pause · . next pose · -/+ speed · 0 normal",
        ];
        for (y, line) in lines.iter().enumerate() {
            if y < rows as usize {
                queue!(
                    frame,
                    MoveTo(0, y as u16),
                    Clear(ClearType::CurrentLine),
                    Print(
                        line.chars()
                            .take(cols.saturating_sub(1) as usize)
                            .collect::<String>()
                    )
                )?;
            }
        }
        if rows > 12 {
            let scope = if local {
                "Workspace override · i inherit global (backs up override)"
            } else {
                "Editing global timings (workspace overrides still win)"
            };
            queue!(
                frame,
                MoveTo(0, 12),
                Clear(ClearType::CurrentLine),
                Print(
                    scope
                        .chars()
                        .take(cols.saturating_sub(1) as usize)
                        .collect::<String>()
                )
            )?;
        }
        if rows > 11 {
            let tuning = format!(
                "t target: {} {}ms · [/] ±50ms · g scope/G promote · D defaults · s save · {}",
                timing_names[timing_selected],
                timings.cycles_ms[timing_selected],
                timing_path.display()
            );
            queue!(
                frame,
                MoveTo(0, 11),
                Clear(ClearType::CurrentLine),
                Print(
                    tuning
                        .chars()
                        .take(cols.saturating_sub(1) as usize)
                        .collect::<String>()
                )
            )?;
        }
        if rows > 4 {
            let label = format!(
                "{} {:.2}x {:.3}s · {} · {} · {} · {notice}",
                if clock.paused { "Paused" } else { "Playing" },
                SPEEDS[clock.speed],
                clock.time.as_secs_f64(),
                states[selected].label(),
                if side_by_side {
                    "comparison"
                } else if text {
                    "text"
                } else {
                    "sprite/auto"
                },
                if still { "still" } else { "animated" }
            );
            queue!(
                frame,
                MoveTo(0, 4),
                Clear(ClearType::CurrentLine),
                Print(
                    label
                        .chars()
                        .take(cols.saturating_sub(1) as usize)
                        .collect::<String>()
                )
            )?;
        }
        if rows >= 11 && cols >= 12 && (!side_by_side || cols >= 44) {
            if side_by_side {
                queue!(
                    frame,
                    MoveTo(2, 5),
                    Print("Sprite / auto"),
                    MoveTo(cols / 2, 5),
                    Print("Text")
                )?;
                pip.draw(&mut frame, states[selected], 2, 6, dirty)?;
                companion.draw(&mut frame, states[selected], cols / 2, 6, dirty)?;
            } else if text {
                companion.draw(&mut frame, states[selected], 2, 6, dirty)?;
            } else {
                pip.draw(&mut frame, states[selected], 2, 6, dirty)?;
            }
        } else if rows > 6 {
            pip.hide(&mut frame)?;
            companion.hide(&mut frame)?;
            queue!(
                frame,
                MoveTo(0, 6),
                Print(
                    "Enlarge window"
                        .chars()
                        .take(cols.saturating_sub(1) as usize)
                        .collect::<String>()
                )
            )?;
        }
        queue!(frame, EndSynchronizedUpdate)?;
        io::stdout().write_all(&frame)?;
        io::stdout().flush()?;
        dirty = false;
        if !event::poll(Duration::from_millis(33))? {
            continue;
        }
        match event::read()? {
            Event::Resize(..) => dirty = true,
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                if matches!(
                    key.code,
                    KeyCode::Left | KeyCode::Right | KeyCode::Char('1'..='4' | 'w' | 'n' | 'd')
                ) {
                    demo = None;
                    notice = "Manual";
                }
                match key.code {
                    KeyCode::Char(' ') | KeyCode::Char('p') => clock.paused = !clock.paused,
                    KeyCode::Char('.') => {
                        clock.paused = true;
                        if still {
                            notice = "Enable motion with r to step";
                        } else {
                            demo = None;
                            notice = "Pose step · manual";
                            clock.time = pip.next_pose(states[selected], clock.time);
                        }
                    }
                    KeyCode::Char('i') if local => {
                        match paths.load(false).and_then(|value| {
                            if paths.workspace.try_exists()? {
                                let backup = paths
                                    .workspace
                                    .with_extension(format!("{}.bak", uuid::Uuid::new_v4()));
                                std::fs::rename(&paths.workspace, backup)?;
                            }
                            Ok(value)
                        }) {
                            Ok(value) => {
                                timings = value;
                                notice = "Inherited global; old override backed up";
                            }
                            Err(_) => notice = "Could not restore global inheritance",
                        }
                    }
                    KeyCode::Char('G') => {
                        local = false;
                        notice = "Current draft moved to global scope; s to save";
                    }
                    KeyCode::Char('g') => match if defaults {
                        Ok(Timings::default())
                    } else {
                        paths.load(!local)
                    } {
                        Ok(value) => {
                            local = !local;
                            timings = value;
                            notice = "Scope changed; unsaved edits discarded";
                        }
                        Err(_) => notice = "Could not load scope; use default override to repair",
                    },
                    KeyCode::Char('D') => {
                        timings = Timings::default();
                        notice = "Defaults restored; s to save";
                    }
                    KeyCode::Char('t') => timing_selected = (timing_selected + 1) % 7,
                    KeyCode::Char('[') => {
                        timings.cycles_ms[timing_selected] = timings.cycles_ms[timing_selected]
                            .saturating_sub(50)
                            .max(100)
                    }
                    KeyCode::Char(']') => {
                        timings.cycles_ms[timing_selected] =
                            (timings.cycles_ms[timing_selected] + 50).min(10000)
                    }
                    KeyCode::Char('s') => {
                        let bytes = serde_json::to_vec_pretty(&timings)?;
                        let temp =
                            timing_path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
                        match std::fs::create_dir_all(timing_path.parent().unwrap())
                            .and_then(|_| std::fs::write(&temp, bytes))
                            .and_then(|_| std::fs::rename(&temp, &timing_path))
                        {
                            Ok(()) => notice = "Timings saved",
                            Err(_) => {
                                let _ = std::fs::remove_file(temp);
                                notice = "Could not save timings";
                            }
                        }
                    }
                    KeyCode::Char('-') => clock.speed = clock.speed.saturating_sub(1),
                    KeyCode::Char('+') | KeyCode::Char('=') => {
                        clock.speed = (clock.speed + 1).min(SPEEDS.len() - 1)
                    }
                    KeyCode::Char('0') => clock.speed = 2,
                    KeyCode::Char('a') => {
                        demo = if demo.is_some() {
                            None
                        } else {
                            Some(clock.time)
                        };
                        last_phase = None;
                        notice = if demo.is_some() { "Demo" } else { "Manual" };
                    }
                    KeyCode::Char('b') => {
                        side_by_side = !side_by_side;
                        dirty = true;
                    }
                    KeyCode::Esc | KeyCode::Char('q') => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Right => selected = (selected + 1) % 4,
                    KeyCode::Left => selected = (selected + 3) % 4,
                    KeyCode::Char(c @ '1'..='4') => selected = (c as u8 - b'1') as usize,
                    KeyCode::Char('w') => {
                        selected = 2;
                        pip.gesture(Gesture::Wake);
                        companion.gesture(Gesture::Wake);
                        notice = "wake";
                    }
                    KeyCode::Char('n') => {
                        selected = 2;
                        pip.gesture(Gesture::Nod);
                        companion.gesture(Gesture::Nod);
                        notice = "nod";
                    }
                    KeyCode::Char('d') => {
                        selected = 0;
                        pip.gesture(Gesture::Done);
                        companion.gesture(Gesture::Done);
                        notice = "done";
                    }
                    KeyCode::Tab | KeyCode::Char('r') => {
                        if key.code == KeyCode::Tab {
                            text = !text;
                            side_by_side = false;
                        } else {
                            pip.hide(&mut io::stdout())?;
                            pip.cleanup().write(&mut io::stdout())?;
                            still = !still;
                            pip = Pip::new(sprite_mode, still);
                            companion = Pip::new(Mode::Text, still);
                            pip.set_preview_time(clock.time);
                            companion.set_preview_time(clock.time);
                        }
                        dirty = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    pip.cleanup().write(&mut io::stdout())?;
    Ok(())
}

const SPEEDS: [f64; 5] = [0.25, 0.5, 1.0, 2.0, 4.0];
struct PreviewClock {
    time: Duration,
    paused: bool,
    speed: usize,
}
impl Default for PreviewClock {
    fn default() -> Self {
        Self {
            time: Duration::ZERO,
            paused: false,
            speed: 2,
        }
    }
}
impl PreviewClock {
    fn advance(&mut self, elapsed: Duration) {
        if !self.paused {
            self.time += elapsed.mul_f64(SPEEDS[self.speed]);
        }
    }
    #[cfg(test)]
    fn step(&mut self) {
        self.paused = true;
        self.time += Duration::from_millis(33);
    }
}

const DEMO: [(usize, &str, Option<Gesture>); 6] = [
    (0, "Demo · idle", None),
    (1, "Demo · thinking", None),
    (2, "Demo · running tools", None),
    (
        2,
        "Demo · tool result received; tools still running",
        Some(Gesture::Nod),
    ),
    (1, "Demo · streaming reply", None),
    (0, "Demo · complete", Some(Gesture::Done)),
];
fn demo_phase(elapsed: Duration) -> usize {
    ((elapsed.as_millis() / 2200) % DEMO.len() as u128) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_pause_step_and_speed_preserve_position() {
        let mut clock = PreviewClock::default();
        clock.advance(Duration::from_secs(1));
        clock.paused = true;
        clock.advance(Duration::from_secs(10));
        assert_eq!(clock.time, Duration::from_secs(1));
        clock.speed = 4;
        clock.step();
        assert_eq!(clock.time, Duration::from_millis(1033));
        clock.paused = false;
        clock.advance(Duration::from_millis(100));
        assert_eq!(clock.time, Duration::from_millis(1433));
    }
    #[test]
    fn demo_cycles_and_keeps_working_through_results() {
        assert_eq!(demo_phase(Duration::ZERO), 0);
        assert_eq!(demo_phase(Duration::from_millis(6599)), 2);
        assert_eq!(demo_phase(Duration::from_millis(6600)), 3);
        assert_eq!(DEMO[3].0, 2);
        assert_eq!(DEMO[3].2, Some(Gesture::Nod));
        assert_eq!(demo_phase(Duration::from_millis(13200)), 0);
    }
}
