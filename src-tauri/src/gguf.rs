//! Reads the header of a GGUF file: what kind of model it is, without loading
//! it. Only the few facts `localmodels.rs` needs are kept; token lists and
//! weights are skipped.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Seek};
use std::path::Path;

/// Values longer than this are skipped. Chat templates are the longest we keep.
const MAX_STRING: u64 = 1 << 20;
/// More keys or tensors than any real model has: the file is damaged.
const MAX_ENTRIES: u64 = 1 << 20;
const MAX_ARRAY: u64 = 1 << 26;

#[derive(Debug, Default)]
pub struct Header {
    pub strings: HashMap<String, String>,
    pub numbers: HashMap<String, u64>,
    pub keys: HashSet<String>,
    pub tensors: HashSet<String>,
}

impl Header {
    pub fn arch(&self) -> Option<&str> {
        self.strings
            .get("general.architecture")
            .map(String::as_str)
            .filter(|a| !a.is_empty())
    }

    pub fn has(&self, key: &str) -> bool {
        self.keys.contains(key)
    }

    pub fn any_tensor(&self, prefix: &str) -> bool {
        self.tensors.iter().any(|t| t.starts_with(prefix))
    }

    /// How the weights are stored, e.g. `Q4_K_M`, from `general.file_type`.
    pub fn quant(&self) -> Option<&'static str> {
        Some(match self.numbers.get("general.file_type")? {
            0 => "F32",
            1 => "F16",
            2 => "Q4_0",
            3 => "Q4_1",
            7 => "Q8_0",
            8 => "Q5_0",
            9 => "Q5_1",
            10 => "Q2_K",
            11 => "Q3_K_S",
            12 => "Q3_K_M",
            13 => "Q3_K_L",
            14 => "Q4_K_S",
            15 => "Q4_K_M",
            16 => "Q5_K_S",
            17 => "Q5_K_M",
            18 => "Q6_K",
            19 => "IQ2_XXS",
            20 => "IQ2_XS",
            21 => "Q2_K_S",
            22 => "IQ3_XS",
            23 => "IQ3_XXS",
            24 => "IQ1_S",
            25 => "IQ4_NL",
            26 => "IQ3_S",
            27 => "IQ3_M",
            28 => "IQ2_S",
            29 => "IQ2_M",
            30 => "IQ4_XS",
            31 => "IQ1_M",
            32 => "BF16",
            36 => "TQ1_0",
            37 => "TQ2_0",
            38 => "MXFP4",
            39 => "NVFP4",
            _ => return None,
        })
    }
}

struct Reader<R> {
    r: R,
}

impl<R: Read + Seek> Reader<R> {
    fn bytes<const N: usize>(&mut self) -> std::io::Result<[u8; N]> {
        let mut b = [0u8; N];
        self.r.read_exact(&mut b)?;
        Ok(b)
    }
    fn u32(&mut self) -> std::io::Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> std::io::Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }
    fn skip(&mut self, n: u64) -> std::io::Result<()> {
        let n = i64::try_from(n).map_err(|_| bad("a length that can't be right"))?;
        self.r.seek_relative(n)
    }
    fn string(&mut self) -> std::io::Result<Option<String>> {
        let n = self.u64()?;
        if n > MAX_STRING {
            self.skip(n)?;
            return Ok(None);
        }
        let mut b = vec![0u8; n as usize];
        self.r.read_exact(&mut b)?;
        Ok(Some(String::from_utf8_lossy(&b).into_owned()))
    }
}

fn bad(why: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, why)
}

const STRING: u32 = 8;
const ARRAY: u32 = 9;

fn width(kind: u32) -> std::io::Result<u64> {
    match kind {
        0 | 1 | 7 => Ok(1),
        2 | 3 => Ok(2),
        4..=6 => Ok(4),
        10..=12 => Ok(8),
        _ => Err(bad("a value type GGUF doesn't have")),
    }
}

/// Reads a file's header. Fails on anything that isn't a whole GGUF header.
pub fn read(path: &Path) -> std::io::Result<Header> {
    let mut r = Reader {
        r: BufReader::with_capacity(1 << 16, std::fs::File::open(path)?),
    };
    if &r.bytes::<4>()? != b"GGUF" {
        return Err(bad("not a GGUF file"));
    }
    let version = r.u32()?;
    if !(2..=3).contains(&version) {
        return Err(bad("a GGUF version this app doesn't read"));
    }
    let tensors = r.u64()?;
    let entries = r.u64()?;
    if tensors > MAX_ENTRIES || entries > MAX_ENTRIES {
        return Err(bad("a header that can't be right"));
    }
    let mut h = Header::default();
    for _ in 0..entries {
        let key = r.string()?.ok_or_else(|| bad("a key that is too long"))?;
        let kind = r.u32()?;
        match kind {
            STRING => {
                if let Some(v) = r.string()? {
                    h.strings.insert(key.clone(), v);
                }
            }
            ARRAY => {
                let of = r.u32()?;
                let n = r.u64()?;
                if n > MAX_ARRAY {
                    return Err(bad("a list that can't be right"));
                }
                if of == STRING {
                    for _ in 0..n {
                        let len = r.u64()?;
                        r.skip(len)?;
                    }
                } else {
                    r.skip(width(of)? * n)?;
                }
            }
            4 => {
                let v = r.u32()?;
                h.numbers.insert(key.clone(), v.into());
            }
            10 => {
                let v = r.u64()?;
                h.numbers.insert(key.clone(), v);
            }
            _ => r.skip(width(kind)?)?,
        }
        h.keys.insert(key);
    }
    for _ in 0..tensors {
        let name = r.string()?.ok_or_else(|| bad("a tensor name too long"))?;
        let dims = r.u32()?;
        if dims > 8 {
            return Err(bad("a tensor shape that can't be right"));
        }
        // Dimensions, then the type (u32) and the offset (u64).
        r.skip(u64::from(dims) * 8 + 12)?;
        h.tensors.insert(name);
    }
    Ok(h)
}

#[cfg(test)]
pub mod testing {
    /// A GGUF header with string keys, one `u32` and tensor names; no weights.
    pub fn file(strings: &[(&str, &str)], file_type: u32, tensors: &[&str]) -> Vec<u8> {
        fn s(out: &mut Vec<u8>, v: &str) {
            out.extend((v.len() as u64).to_le_bytes());
            out.extend(v.as_bytes());
        }
        let mut out = b"GGUF".to_vec();
        out.extend(3u32.to_le_bytes());
        out.extend((tensors.len() as u64).to_le_bytes());
        out.extend((strings.len() as u64 + 2).to_le_bytes());
        for (k, v) in strings {
            s(&mut out, k);
            out.extend(8u32.to_le_bytes());
            s(&mut out, v);
        }
        s(&mut out, "general.file_type");
        out.extend(4u32.to_le_bytes());
        out.extend(file_type.to_le_bytes());
        s(&mut out, "tokenizer.ggml.tokens");
        out.extend(9u32.to_le_bytes());
        out.extend(8u32.to_le_bytes());
        out.extend(2u64.to_le_bytes());
        s(&mut out, "<s>");
        s(&mut out, "hi");
        for t in tensors {
            s(&mut out, t);
            out.extend(1u32.to_le_bytes());
            out.extend(4u64.to_le_bytes());
            out.extend(0u32.to_le_bytes());
            out.extend(0u64.to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_header_and_refuses_junk() {
        let dir = std::env::temp_dir().join(format!("oh-ggufh-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.gguf");
        let whole = testing::file(
            &[("general.architecture", "qwen3")],
            15,
            &["token_embd.weight", "v.blk.0"],
        );
        std::fs::write(&p, &whole).unwrap();
        let h = read(&p).unwrap();
        assert_eq!(h.arch(), Some("qwen3"));
        assert_eq!(h.quant(), Some("Q4_K_M"));
        assert!(h.has("tokenizer.ggml.tokens"));
        assert!(h.any_tensor("v.") && !h.any_tensor("mm."));

        std::fs::write(&p, &whole[..60]).unwrap();
        assert!(read(&p).is_err(), "cut short");
        std::fs::write(&p, b"PK\x03\x04 a zip file").unwrap();
        assert!(read(&p).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
