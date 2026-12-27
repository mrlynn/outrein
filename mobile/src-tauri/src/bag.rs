//! Photos and files that wait on the phone until the Mac has them. The screens
//! know which note each belongs to; this only keeps the bytes, by id.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use outrein_phone_link::{LARGEST, PIECE, Request};

use crate::keeper::Keeper;

/// What the screens show when the file is no longer here.
const GONE: &str = "That isn’t on this phone any more. Add it again.";

/// Ids are made by this app. Anything else could name another place.
pub fn at(folder: &Path, id: &str) -> Option<PathBuf> {
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '-';
    (!id.is_empty() && id.len() <= 80 && id.chars().all(fine)).then(|| folder.join(id))
}

pub fn put(folder: &Path, id: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > LARGEST {
        return Err(format!("That is over {} MB.", LARGEST / (1024 * 1024)));
    }
    let file = at(folder, id).ok_or(GONE)?;
    let write = || {
        std::fs::create_dir_all(folder)?;
        std::fs::write(&file, bytes)
    };
    write().map_err(|_: std::io::Error| "That couldn’t be kept on this phone.".into())
}

pub fn get(folder: &Path, id: &str) -> Option<Vec<u8>> {
    std::fs::read(at(folder, id)?).ok()
}

/// Deletes everything no note needs any more.
pub fn keep(folder: &Path, ids: &[String]) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name();
        if !ids.iter().any(|id| name.to_str() == Some(id)) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// Brings one to the Mac, a piece at a time, so that messages and answers get
/// through in between and only a little of it is in memory.
pub async fn send(keeper: &Keeper, folder: &Path, id: &str, name: &str) -> Result<(), String> {
    let path = at(folder, id).ok_or(GONE)?;
    let mut file = std::fs::File::open(path).map_err(|_| GONE)?;
    let mut done = 0;
    loop {
        let mut piece = Vec::with_capacity(PIECE);
        let read = (&mut file).take(PIECE as u64).read_to_end(&mut piece);
        read.map_err(|_| GONE)?;
        // An empty file is still one piece.
        if piece.is_empty() && done > 0 {
            return Ok(());
        }
        let last = piece.len() < PIECE;
        let what = Request::Bring {
            file: id.into(),
            name: name.into(),
            at: done,
            data: B64.encode(&piece),
        };
        done += piece.len();
        keeper.please(what).await?;
        if last {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_no_note_needs_goes_and_no_id_leaves_the_folder() {
        let folder = std::env::temp_dir().join(format!("outrein-bag-{}", std::process::id()));
        put(&folder, "a-1", b"one").unwrap();
        put(&folder, "b-2", b"two").unwrap();
        assert!(put(&folder, "../c", b"three").is_err());
        assert!(put(&folder, "", b"three").is_err());
        keep(&folder, &["b-2".into()]);
        assert_eq!(get(&folder, "a-1"), None);
        assert_eq!(get(&folder, "b-2").unwrap(), b"two");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
