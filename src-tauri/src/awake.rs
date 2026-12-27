//! Keeps the Mac from falling asleep by itself for as long as a value lives.
//! The screen may still go dark, and a laptop that is closed still sleeps.

use std::process::Child;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Always,
    /// Only while it has power, so a battery isn't drained.
    PluggedIn,
}

pub struct Awake(Option<Child>);

impl Awake {
    pub fn hold(when: When) -> Self {
        if !cfg!(target_os = "macos") {
            return Self(None);
        }
        let how = match when {
            When::Always => "-i",
            When::PluggedIn => "-s",
        };
        // Ends with Outrein, also when Outrein doesn't get to say goodbye.
        let pid = std::process::id().to_string();
        let mut hold = std::process::Command::new("caffeinate");
        Self(hold.args([how, "-w", &pid]).spawn().ok())
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
