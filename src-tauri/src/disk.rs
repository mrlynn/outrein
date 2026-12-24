//! Room on the disk a download goes to.
//!
//! macOS has two answers to "how much is free". `df` counts the bytes nothing
//! uses. Finder adds what macOS clears when the disk gets low, such as caches
//! and local Time Machine snapshots, and on a nearly full disk that can be
//! most of it. Outrein shows and checks Finder's number ([`available`]), so it
//! agrees with the rest of the Mac.
//!
//! That space isn't empty yet, and macOS doesn't always free all of it. So a
//! download looks at the empty space as it goes ([`make_room`]), gives macOS
//! time to clear some, and stops before the disk is full if none comes.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Downloads leave this much empty, so other apps can still save.
const KEEP_EMPTY: u64 = 1_000_000_000;
/// How many bytes a download writes between two looks at the disk.
pub const CHECK_EVERY: u64 = 64 * 1024 * 1024;
/// How long macOS gets to clear space. It usually takes a few seconds.
const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_secs(1);

/// What a download says when the room never came. `firstrun::classify_failure`
/// and `failures.ts` know it by "Not enough disk".
pub const FULL: &str = "Not enough disk space to finish. macOS was expected to clear some, but didn't free enough. What already came down is kept: free some space, then try again.";

/// Bytes free on the volume holding `dir`, counted as Finder does. `dir`
/// doesn't have to exist yet.
pub fn available(dir: &Path) -> Option<u64> {
    let mut probe = dir;
    while !probe.exists() {
        probe = probe.parent()?;
    }
    // Volumes macOS clears nothing on, such as USB drives, can answer 0.
    empty(probe).max(with_purgeable(probe))
}

/// Bytes nothing uses, as `df` counts them.
#[allow(clippy::unnecessary_cast)] // The field types differ between systems.
fn empty(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` ends in NUL, and `stat` is only read after a success.
    let stat = unsafe {
        if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

#[cfg(target_os = "macos")]
fn with_purgeable(dir: &Path) -> Option<u64> {
    use objc2_foundation::{
        NSArray, NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
    };
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(dir.to_str()?));
        // SAFETY: a constant that Foundation exports.
        let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[key]))
            .ok()?;
        let bytes = values.objectForKey(key)?.downcast::<NSNumber>().ok()?;
        u64::try_from(bytes.as_i64()).ok()
    })
}

#[cfg(not(target_os = "macos"))]
fn with_purgeable(_dir: &Path) -> Option<u64> {
    None
}

/// Returns once `dir`'s volume has room to go on, waiting for macOS to clear
/// some if it must; [`FULL`] when it doesn't. A cancel ends the wait at once,
/// and the caller sees the flag itself.
pub async fn make_room(dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
    wait_for(|| empty(dir), cancel, PATIENCE, PAUSE).await
}

async fn wait_for(
    empty: impl Fn() -> Option<u64>,
    cancel: &AtomicBool,
    patience: Duration,
    pause: Duration,
) -> Result<(), String> {
    let start = Instant::now();
    while empty().is_some_and(|b| b < KEEP_EMPTY) && !cancel.load(Ordering::Relaxed) {
        if start.elapsed() >= patience {
            return Err(FULL.into());
        }
        tokio::time::sleep(pause).await;
    }
    Ok(())
}

/// A failed write, in words.
pub fn write_error(file: &str, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull {
        FULL.into()
    } else {
        format!("Could not write {file}: {e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn counts_at_least_the_empty_space() {
        let tmp = std::env::temp_dir();
        assert!(empty(&tmp).is_some_and(|b| b > 0));
        // A folder that isn't there yet answers for the one that will hold it.
        assert!(available(&tmp.join("not/there/yet")).is_some_and(|b| b > 0));
    }

    /// Finder's number, not `df`'s: the two differ whenever macOS has
    /// something to clear, and this one must come from the system.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_reports_what_it_can_clear() {
        let home = dirs::home_dir().unwrap();
        assert!(with_purgeable(&home).is_some_and(|b| b > 0));
    }

    #[tokio::test]
    async fn waits_for_macos_to_clear_space() {
        let looks = Cell::new(0);
        let clearing = || {
            looks.set(looks.get() + 1);
            Some(if looks.get() < 4 { 0 } else { KEEP_EMPTY })
        };
        let on = AtomicBool::new(false);
        let ms = Duration::from_millis;
        assert_eq!(wait_for(clearing, &on, ms(5000), ms(1)).await, Ok(()));
        assert_eq!(looks.get(), 4);

        let stuck = wait_for(|| Some(KEEP_EMPTY - 1), &on, ms(5), ms(1)).await;
        assert_eq!(stuck, Err(FULL.into()));
        assert_eq!(crate::firstrun::classify_failure(FULL).kind, "disk");

        // An unknown amount doesn't hold a download up, and Stop ends the wait.
        assert_eq!(wait_for(|| None, &on, ms(5), ms(1)).await, Ok(()));
        on.store(true, Ordering::Relaxed);
        assert_eq!(wait_for(|| Some(0), &on, ms(5000), ms(1)).await, Ok(()));
    }

    #[test]
    fn a_full_disk_is_named() {
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(write_error("a.gguf", &full), FULL);
        let other = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(write_error("a.gguf", &other).starts_with("Could not write a.gguf"));
    }
}
