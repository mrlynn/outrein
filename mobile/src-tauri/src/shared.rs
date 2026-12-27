//! What other apps shared to Pip. The share sheet (`ios/Share`) is a program of
//! its own, and leaves each thing as a file in a folder the two have in common.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The same as in `ios/Share/ShareViewController.swift`.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    /// The file's name, without its ending.
    pub id: String,
    pub at: f64,
    pub note: String,
    pub title: String,
    pub link: String,
    pub text: String,
    pub files: Vec<File>,
}

/// A photo or file, beside the note as `<id>-<place in this list>`.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    /// What it is called in the bag. Set when it is read.
    pub id: String,
    pub name: String,
    pub picture: bool,
}

/// Far more than the share sheet writes.
const LONGEST: u64 = 1024 * 1024;

#[cfg(target_os = "ios")]
pub fn folder() -> Option<PathBuf> {
    use objc2_foundation::{NSFileManager, NSString};

    let group = NSString::from_str("group.com.outrein.mobile");
    let url = NSFileManager::defaultManager()
        .containerURLForSecurityApplicationGroupIdentifier(&group)?;
    Some(PathBuf::from(url.path()?.to_string()).join("shared"))
}

#[cfg(not(target_os = "ios"))]
pub fn folder() -> Option<PathBuf> {
    None
}

/// Oldest first, with their photos and files moved to the `bag`. A note that
/// can't be read is left out.
pub fn read(folder: &Path, bag: &Path) -> Vec<Shared> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let paths: Vec<PathBuf> = files.map(|f| f.path()).collect();
    let mut all: Vec<Shared> = paths.iter().filter_map(|p| one(p)).collect();
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    for shared in &mut all {
        for (n, file) in shared.files.iter_mut().enumerate() {
            file.id = format!("{}-{n}", shared.id);
            let _ = std::fs::create_dir_all(bag);
            // Already there when the app was closed halfway last time.
            let _ = std::fs::rename(folder.join(&file.id), bag.join(&file.id));
        }
    }
    for path in paths.iter().filter(|p| left_behind(p)) {
        let _ = std::fs::remove_file(path);
    }
    all
}

/// The sheet writes the note last. A photo that is still here much later
/// never got one.
fn left_behind(file: &Path) -> bool {
    let old = |t: std::time::SystemTime| t.elapsed().is_ok_and(|d| d.as_secs() > 60 * 60);
    file.extension().is_none() && file.metadata().and_then(|m| m.modified()).is_ok_and(old)
}

fn one(file: &Path) -> Option<Shared> {
    if file.extension()? != "json" || file.metadata().ok()?.len() > LONGEST {
        return None;
    }
    let shared: Shared = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    Some(Shared {
        id: file.file_stem()?.to_str()?.into(),
        ..shared
    })
}

pub fn drop(folder: &Path, id: &str) -> std::io::Result<()> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    std::fs::remove_file(folder.join(id).with_extension("json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_shared_is_read_in_order_and_goes_once() {
        let folder = std::env::temp_dir().join(format!("outrein-shared-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
        write(
            "B-2.json",
            r#"{"at": 2, "text": "second", "files": [{"name": "Photo", "picture": true}]}"#,
        );
        write("B-2-0", "a photo");
        write(
            "A-1.json",
            r#"{"at": 1, "link": "https://a.example", "id": "../x"}"#,
        );
        write("broken.json", "{");
        write("other.txt", "{}");

        let bag = folder.join("bag");
        let all = read(&folder, &bag);
        let ids: Vec<_> = all.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["A-1", "B-2"]);
        assert_eq!(all[1].text, "second");
        assert_eq!(all[1].files[0].id, "B-2-0");
        assert!(!folder.join("B-2-0").exists() && bag.join("B-2-0").exists());
        // Read again before the note was dropped, it is the same.
        assert_eq!(read(&folder, &bag), all);

        assert!(super::drop(&folder, "../B-2").is_err());
        super::drop(&folder, "A-1").unwrap();
        assert_eq!(read(&folder, &bag).len(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(read(&folder, &bag).is_empty());
    }
}
