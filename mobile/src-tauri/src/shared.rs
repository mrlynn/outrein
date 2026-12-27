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

/// Oldest first. A file that can't be read is left out.
pub fn read(folder: &Path) -> Vec<Shared> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<Shared> = files.filter_map(|f| one(&f.path())).collect();
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    all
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
        write("B-2.json", r#"{"at": 2, "text": "second"}"#);
        write(
            "A-1.json",
            r#"{"at": 1, "link": "https://a.example", "id": "../x"}"#,
        );
        write("broken.json", "{");
        write("other.txt", "{}");

        let all = read(&folder);
        let ids: Vec<_> = all.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["A-1", "B-2"]);
        assert_eq!(all[1].text, "second");

        assert!(super::drop(&folder, "../B-2").is_err());
        super::drop(&folder, "A-1").unwrap();
        assert_eq!(read(&folder).len(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(read(&folder).is_empty());
    }
}
