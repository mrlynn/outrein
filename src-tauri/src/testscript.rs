//! Shell scripts that stand in for real programs in tests.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes `body` to `path` as a script that can be run straight away.
///
/// Another process does the writing. If a test wrote the file itself, a program
/// that some other test starts at that moment would inherit the open file, and
/// Linux then refuses to run the script ("Text file busy").
pub fn write(path: &Path, body: &str) {
    let mut sh = Command::new("sh")
        .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = sh.stdin.take().unwrap();
    write!(input, "#!/bin/sh\n{body}\n").unwrap();
    drop(input);
    assert!(sh.wait().unwrap().success());
}
