//! Timing drafts stay separate from the running session until saved.
use super::motion::{TimingPaths, Timings};
use crossterm::event::KeyCode;
use std::io;

pub(super) struct Settings {
    pub paths: TimingPaths,
    pub local: bool,
    pub selected: usize,
    pub notice: String,
    drafts: [Timings; 2],
    originals: [Option<Vec<u8>>; 2],
    changed: [bool; 2],
}
fn read(path: &std::path::Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
impl Settings {
    pub fn new(paths: TimingPaths) -> io::Result<Self> {
        let drafts = [paths.load(false)?, paths.load(true)?];
        let originals = [read(&paths.global)?, read(&paths.workspace)?];
        Ok(Self {
            paths,
            local: originals[1].is_some(),
            selected: 0,
            notice: "Edits apply only after saving. Esc discards unsaved drafts.".into(),
            drafts,
            originals,
            changed: [false; 2],
        })
    }
    pub fn key(&mut self, key: KeyCode) -> io::Result<bool> {
        let i = usize::from(self.local);
        match key {
            KeyCode::Esc => return Ok(true),
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = (self.selected + 1).min(6),
            KeyCode::Tab | KeyCode::Char('g') => self.local = !self.local,
            KeyCode::Left | KeyCode::Char('-') => {
                self.drafts[i].cycles_ms[self.selected] = self.drafts[i].cycles_ms[self.selected]
                    .saturating_sub(50)
                    .max(100);
                self.changed[i] = true;
            }
            KeyCode::Right | KeyCode::Char('+') | KeyCode::Char('=') => {
                self.drafts[i].cycles_ms[self.selected] =
                    (self.drafts[i].cycles_ms[self.selected] + 50).min(10000);
                self.changed[i] = true;
            }
            KeyCode::Char('D') => {
                self.drafts[i] = Timings::default();
                self.changed[i] = true;
                self.notice = "Defaults restored in draft; s saves this scope.".into();
            }
            KeyCode::Char('R') => {
                self.drafts[i] = self.paths.load(self.local)?;
                self.originals[i] = read(self.paths.path(self.local))?;
                self.changed[i] = false;
                self.notice = "Scope reloaded; unsaved edits discarded.".into();
            }
            KeyCode::Char('s') => {
                let path = self.paths.path(self.local);
                if read(path)? != self.originals[i] {
                    self.notice = "File changed externally. R reloads before saving.".into();
                    return Ok(false);
                }
                let bytes = serde_json::to_vec_pretty(&self.drafts[i])?;
                std::fs::create_dir_all(path.parent().unwrap())?;
                let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
                if let Err(e) =
                    std::fs::write(&temp, &bytes).and_then(|_| std::fs::rename(&temp, path))
                {
                    let _ = std::fs::remove_file(temp);
                    return Err(e);
                }
                self.originals[i] = Some(bytes);
                self.changed[i] = false;
                self.notice =
                    "Saved. Active timings refresh automatically; workspace overrides win.".into();
            }
            _ => {}
        }
        Ok(false)
    }
    pub fn lines(&self, active: &str) -> Vec<String> {
        let i = usize::from(self.local);
        let mut lines = vec![
            "Outrein · Pip settings".into(),
            format!(
                "Active: {active} · Editing: {}{}",
                if self.local { "workspace" } else { "global" },
                if self.changed[i] { " · unsaved" } else { "" }
            ),
            self.paths.path(self.local).display().to_string(),
            "↑/↓ select · ←/→ ±50ms · Tab scope · D defaults · s save · R reload · Esc close"
                .into(),
            String::new(),
        ];
        for (n, name) in [
            "Idle",
            "Listening",
            "Thinking",
            "Working",
            "Wake",
            "Nod",
            "Done",
        ]
        .iter()
        .enumerate()
        {
            lines.push(format!(
                "{} {name:<12} {:>5} ms",
                if n == self.selected { "›" } else { " " },
                self.drafts[i].cycles_ms[n]
            ));
        }
        lines.push(self.notice.clone());
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drafts_are_scoped_and_saving_detects_external_changes() {
        let root = std::env::temp_dir().join(format!("pip-panel-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("work")).unwrap();
        let paths = TimingPaths::new(&root, &root.join("work"));
        let mut panel = Settings::new(paths).unwrap();
        panel.key(KeyCode::Right).unwrap();
        assert!(!panel.paths.global.exists());
        panel.key(KeyCode::Tab).unwrap();
        assert_eq!(panel.drafts[1].cycles_ms[0], 4400);
        panel.key(KeyCode::Tab).unwrap();
        assert_eq!(panel.drafts[0].cycles_ms[0], 4450);
        panel.key(KeyCode::Char('s')).unwrap();
        assert_eq!(
            Timings::load(&panel.paths.global).unwrap().cycles_ms[0],
            4450
        );
        std::fs::write(
            &panel.paths.global,
            serde_json::to_vec(&Timings::default()).unwrap(),
        )
        .unwrap();
        panel.key(KeyCode::Right).unwrap();
        panel.key(KeyCode::Char('s')).unwrap();
        assert!(panel.notice.contains("externally"));
        assert_eq!(
            Timings::load(&panel.paths.global).unwrap().cycles_ms[0],
            4400
        );
        panel.key(KeyCode::Char('R')).unwrap();
        assert_eq!(panel.drafts[0].cycles_ms[0], 4400);
        assert!(panel.key(KeyCode::Esc).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }
}
