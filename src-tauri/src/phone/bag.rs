//! Photos and files a phone has brought, until it says what they are for.

use std::collections::VecDeque;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use outrein_phone_link::{LARGEST, PIECE};

use crate::attach::{self, Attachment};
use crate::error::{AppError, AppResult};
use crate::vision;

/// Everything one phone can have here at once.
const ROOM: usize = 2 * LARGEST;

struct Item {
    id: String,
    name: String,
    bytes: Arc<Vec<u8>>,
}

/// One link's, and gone with it.
#[derive(Default)]
pub struct Bag(VecDeque<Item>);

/// What a message carries, as a run takes it.
#[derive(Default)]
pub struct Read {
    pub images: Vec<String>,
    pub attachments: Vec<Attachment>,
}

impl Bag {
    /// Adds a piece. The first starts the file over, and the others must follow
    /// each other, so nothing is ever put together wrong.
    pub fn add(&mut self, id: &str, name: &str, at: usize, data: &str) -> Result<(), String> {
        let piece = B64.decode(data).map_err(|_| "That file arrived damaged.")?;
        if piece.len() > PIECE {
            return Err("That file arrived damaged.".into());
        }
        if at == 0 {
            self.0.retain(|i| i.id != id);
            self.0.push_back(Item {
                id: id.into(),
                name: plain(name),
                bytes: Arc::default(),
            });
        }
        let item = self.0.iter_mut().find(|i| i.id == id);
        let item = item.filter(|i| i.bytes.len() == at);
        let item = item.ok_or("That file arrived damaged.")?;
        if at + piece.len() > LARGEST {
            let why = format!("{} is over {} MB.", item.name, LARGEST / (1024 * 1024));
            self.0.retain(|i| i.id != id);
            return Err(why);
        }
        Arc::make_mut(&mut item.bytes).extend(piece);
        // What was brought first and never said makes room.
        while self.0.iter().map(|i| i.bytes.len()).sum::<usize>() > ROOM {
            self.0.pop_front();
        }
        Ok(())
    }

    /// These files, in this order. They stay until [`Self::drop`], since the
    /// message may have to be said again.
    pub fn get(&self, ids: &[String]) -> Option<Vec<(String, Arc<Vec<u8>>)>> {
        let one = |id: &String| {
            let item = self.0.iter().find(|i| i.id == *id)?;
            Some((item.name.clone(), item.bytes.clone()))
        };
        ids.iter().map(one).collect()
    }

    pub fn forget(&mut self, ids: &[String]) {
        self.0.retain(|i| !ids.contains(&i.id));
    }
}

/// A name to show, and never a place.
fn plain(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = last.chars().filter(|c| !c.is_control()).take(120).collect();
    match name.trim() {
        "" => "File".into(),
        n => n.into(),
    }
}

/// Reads them as the window would: pictures to look at, and the text of
/// everything else.
pub fn read(files: &[(String, Arc<Vec<u8>>)]) -> AppResult<Read> {
    let mut out = Read::default();
    for (name, bytes) in files {
        if vision::sniff_mime(bytes).is_some() {
            out.images.push(vision::encode_bytes(bytes, name)?);
        } else {
            out.attachments.push(attach::read(name, bytes)?);
        }
    }
    if out.images.len() > vision::MAX_IMAGES {
        let most = vision::MAX_IMAGES;
        return Err(AppError::Other(format!(
            "Send at most {most} pictures at once."
        )));
    }
    attach::check(&out.attachments)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_put_together_in_order_or_not_at_all() {
        let mut bag = Bag::default();
        let ids = |s: &str| vec![s.to_string()];
        let add =
            |bag: &mut Bag, at, text: &str| bag.add("f", "../notes/a.md", at, &B64.encode(text));
        assert!(add(&mut bag, 3, "late").is_err());
        add(&mut bag, 0, "# Pl").unwrap();
        add(&mut bag, 4, "an").unwrap();
        assert!(add(&mut bag, 4, "an").is_err());
        let got = bag.get(&ids("f")).unwrap();
        assert_eq!(
            (got[0].0.as_str(), got[0].1.as_slice()),
            ("a.md", &b"# Plan"[..])
        );
        // The link went halfway, and it is brought again.
        add(&mut bag, 0, "# New").unwrap();
        assert_eq!(bag.get(&ids("f")).unwrap()[0].1.as_slice(), b"# New");
        bag.forget(&ids("f"));
        assert!(bag.get(&ids("f")).is_none());
    }

    #[test]
    fn a_bag_has_an_end() {
        let mut bag = Bag::default();
        let piece = B64.encode(vec![b'a'; PIECE]);
        for n in 0..LARGEST / PIECE {
            bag.add("big", "big.txt", n * PIECE, &piece).unwrap();
        }
        assert!(bag.add("big", "big.txt", LARGEST, &piece).is_err());
        assert!(bag.get(&["big".into()]).is_none());
        for f in ["one", "two", "three"] {
            for n in 0..LARGEST / PIECE {
                bag.add(f, f, n * PIECE, &piece).unwrap();
            }
        }
        assert!(bag.get(&["one".into()]).is_none());
        assert!(bag.get(&["two".into(), "three".into()]).is_some());
    }

    #[test]
    fn pictures_are_seen_and_files_are_read() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0].to_vec();
        let all = [
            ("Photo".to_string(), Arc::new(png)),
            ("a.md".to_string(), Arc::new(b"# Plan".to_vec())),
        ];
        let read = super::read(&all).unwrap();
        assert_eq!((read.images.len(), read.attachments.len()), (1, 1));
        assert_eq!(read.attachments[0].text, "# Plan");
        let zip = [("a.zip".to_string(), Arc::new(vec![0, 1, 2, 255]))];
        assert!(super::read(&zip).is_err());
    }
}
