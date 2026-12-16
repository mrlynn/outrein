//! The one-time move from the app's old name, OpenHarness, to Outrein.
//!
//! The bundle identifier changed from `dev.openharness.app` to
//! `com.outrein.app`, and macOS keys the app's data folder and its web view's
//! storage (localStorage) by that identifier. So before anything opens them,
//! [`migrate`] moves both folders to their new names and leaves a link at each
//! old path. The links keep every absolute path saved under the old folder
//! working: chat scratch folders in the database, the image engine's Python
//! venv, plugin roots. The database file is renamed from `openharness.db` to
//! `outrein.db` in the same step.
//!
//! Keychain entries move lazily: see `secrets::OLD_SERVICE`. macOS privacy
//! grants (Accessibility, Screen Recording) can't be moved; they're asked for
//! again under the new name.

use std::io;
use std::path::Path;

/// The bundle identifier, as in tauri.conf.json.
pub const IDENTIFIER: &str = "com.outrein.app";
/// The bundle identifier before the rename.
pub const OLD_IDENTIFIER: &str = "dev.openharness.app";
/// The database file in the data folder.
pub const DB_FILE: &str = "outrein.db";
/// The database file before the rename.
pub const OLD_DB_FILE: &str = "openharness.db";

/// Runs the move once, before the window or the headless runner opens any data.
/// Does nothing when there is nothing under the old name, or when the new
/// folders already exist. Failures are printed and otherwise ignored: the app
/// still starts, just without the old data.
pub fn migrate() {
    if let Some(base) = dirs::data_dir()
        && let Err(e) = move_folder(&base.join(OLD_IDENTIFIER), &base.join(IDENTIFIER))
    {
        eprintln!("could not move the data from OpenHarness: {e}");
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        let webkit = home.join("Library").join("WebKit");
        if let Err(e) = move_folder(&webkit.join(OLD_IDENTIFIER), &webkit.join(IDENTIFIER)) {
            eprintln!("could not move the settings from OpenHarness: {e}");
        }
    }
}

/// Moves `old` to `new` and leaves a link at `old` pointing to `new`. Returns
/// whether it moved anything. Leaves both alone when `old` is missing or is
/// already a link, or when `new` exists.
pub fn move_folder(old: &Path, new: &Path) -> io::Result<bool> {
    let is_real_dir = std::fs::symlink_metadata(old)
        .map(|m| m.is_dir())
        .unwrap_or(false);
    if !is_real_dir || new.exists() {
        return Ok(false);
    }
    std::fs::rename(old, new)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(new, old)?;
    Ok(true)
}

/// Renames the database (and its WAL and shared-memory files) in `dir` from
/// its old name, unless a database under the new name is already there.
pub fn rename_db(dir: &Path) -> io::Result<()> {
    if dir.join(DB_FILE).exists() || !dir.join(OLD_DB_FILE).exists() {
        return Ok(());
    }
    for suffix in ["-wal", "-shm", ""] {
        let old = dir.join(format!("{OLD_DB_FILE}{suffix}"));
        if old.exists() {
            std::fs::rename(old, dir.join(format!("{DB_FILE}{suffix}")))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("outrein-rename-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn moves_the_old_folder_and_links_it() {
        let base = tmp();
        let old = base.join(OLD_IDENTIFIER);
        let new = base.join(IDENTIFIER);
        std::fs::create_dir_all(old.join("engine/venv")).unwrap();
        std::fs::write(old.join(OLD_DB_FILE), "db").unwrap();
        std::fs::write(old.join("engine/venv/pyvenv.cfg"), "cfg").unwrap();

        assert!(move_folder(&old, &new).unwrap());
        assert_eq!(
            std::fs::read_to_string(new.join(OLD_DB_FILE)).unwrap(),
            "db"
        );
        // Paths saved under the old name still resolve.
        assert_eq!(
            std::fs::read_to_string(old.join("engine/venv/pyvenv.cfg")).unwrap(),
            "cfg"
        );
        assert!(
            std::fs::symlink_metadata(&old)
                .unwrap()
                .file_type()
                .is_symlink()
        );

        // A second run finds the link and leaves everything alone.
        assert!(!move_folder(&old, &new).unwrap());
    }

    #[test]
    fn leaves_an_existing_new_folder_alone() {
        let base = tmp();
        let old = base.join(OLD_IDENTIFIER);
        let new = base.join(IDENTIFIER);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        assert!(!move_folder(&old, &new).unwrap());
        assert!(std::fs::symlink_metadata(&old).unwrap().is_dir());
    }

    #[test]
    fn nothing_to_move_is_fine() {
        let base = tmp();
        assert!(!move_folder(&base.join(OLD_IDENTIFIER), &base.join(IDENTIFIER)).unwrap());
        assert!(!base.join(IDENTIFIER).exists());
    }

    #[test]
    fn renames_the_database_with_its_wal() {
        let dir = tmp();
        std::fs::write(dir.join(OLD_DB_FILE), "db").unwrap();
        std::fs::write(dir.join(format!("{OLD_DB_FILE}-wal")), "wal").unwrap();
        rename_db(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(DB_FILE)).unwrap(), "db");
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("{DB_FILE}-wal"))).unwrap(),
            "wal"
        );
        assert!(!dir.join(OLD_DB_FILE).exists());
    }

    #[test]
    fn keeps_a_database_already_under_the_new_name() {
        let dir = tmp();
        std::fs::write(dir.join(OLD_DB_FILE), "old").unwrap();
        std::fs::write(dir.join(DB_FILE), "new").unwrap();
        rename_db(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(DB_FILE)).unwrap(), "new");
        assert!(dir.join(OLD_DB_FILE).exists());
    }
}
