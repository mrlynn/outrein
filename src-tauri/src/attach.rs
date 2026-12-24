//! Files attached to a message: PDFs, text and code. The text is read once,
//! when the file is attached, and saved with the message. The model gets
//! each file's text ahead of what the person typed; the chat shows a chip.

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// The largest file accepted, before any reading.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Text kept from one file. Longer files are cut, and the cut is marked.
pub const MAX_CHARS: usize = 200_000;
/// Files on one message.
pub const MAX_FILES: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub name: String,
    /// `pdf` or `text`; from a mention (mentions.rs) also `folder` or `recipe`.
    pub kind: String,
    /// The file's size in bytes.
    pub size: u64,
    /// The text read from the file.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<u32>,
    /// True when the text was cut at `MAX_CHARS`.
    #[serde(default)]
    pub truncated: bool,
    /// On project files: kept in the library and found by search, not pasted
    /// into every prompt (library.rs). False on everything else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unpinned: bool,
    /// How the message names it when it came from an `@` mention, `@` included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention: Option<String>,
    /// Where a mentioned file or folder is, as the file tools take it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Extensions read as text even when they are not in a MIME table.
const TEXT_EXTENSIONS: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "rst",
    "org",
    "csv",
    "tsv",
    "json",
    "jsonl",
    "ndjson",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "env",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "less",
    "svg",
    "log",
    "sql",
    "graphql",
    "gql",
    "proto",
    "rs",
    "py",
    "pyi",
    "js",
    "mjs",
    "cjs",
    "jsx",
    "ts",
    "tsx",
    "go",
    "java",
    "kt",
    "kts",
    "swift",
    "m",
    "mm",
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "hh",
    "cs",
    "fs",
    "rb",
    "php",
    "pl",
    "lua",
    "r",
    "jl",
    "scala",
    "clj",
    "ex",
    "exs",
    "erl",
    "hs",
    "ml",
    "dart",
    "zig",
    "nim",
    "v",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "dockerfile",
    "makefile",
    "cmake",
    "gradle",
    "tf",
    "hcl",
    "nix",
    "vue",
    "svelte",
    "astro",
    "tex",
    "bib",
    "srt",
    "vtt",
    "ipynb",
    "patch",
    "diff",
    "lock",
    "gitignore",
];

fn extension(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .to_lowercase();
    match base.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_string(),
        // Files such as `Makefile` or `.gitignore` are named by their kind.
        _ => base.trim_start_matches('.').to_string(),
    }
}

fn cut(text: String) -> (String, bool) {
    if text.chars().count() <= MAX_CHARS {
        return (text, false);
    }
    (text.chars().take(MAX_CHARS).collect(), true)
}

/// Tidies extracted PDF text: no runs of blank lines or trailing spaces.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

fn read_pdf(bytes: &[u8]) -> AppResult<(String, u32)> {
    // The PDF reader can panic on unusual files; a bad file must not take the app down.
    let pages = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .map_err(|_| AppError::Other("This PDF couldn't be read.".into()))?
        .map_err(|e| AppError::Other(format!("This PDF couldn't be read: {e}")))?;
    let count = pages.len() as u32;
    let text = pages
        .iter()
        .enumerate()
        .map(|(i, p)| format!("[Page {}]\n{}", i + 1, tidy(p)))
        .collect::<Vec<_>>()
        .join("\n\n");
    if pages.iter().all(|p| p.trim().is_empty()) {
        return Err(AppError::Other(
            "This PDF has no text to read. It may be scanned pages; attach them as images instead."
                .into(),
        ));
    }
    Ok((text, count))
}

/// Reads an attached file. `name` decides PDF or text; anything else that is
/// valid UTF-8 without NUL bytes is read as text too.
pub fn read(name: &str, bytes: &[u8]) -> AppResult<Attachment> {
    if bytes.len() > MAX_BYTES {
        return Err(AppError::Other(format!(
            "{name} is larger than {} MB.",
            MAX_BYTES / (1024 * 1024)
        )));
    }
    let ext = extension(name);
    let size = bytes.len() as u64;
    if ext == "pdf" || bytes.starts_with(b"%PDF-") {
        let (text, pages) = read_pdf(bytes)?;
        let (text, truncated) = cut(text);
        return Ok(Attachment {
            name: name.to_string(),
            kind: "pdf".into(),
            size,
            text,
            pages: Some(pages),
            truncated,
            unpinned: false,
            mention: None,
            path: None,
        });
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(t) if !t.contains('\0') => t.replace("\r\n", "\n"),
        _ if TEXT_EXTENSIONS.contains(&ext.as_str()) => String::from_utf8_lossy(bytes)
            .replace('\0', "")
            .replace("\r\n", "\n"),
        _ => {
            return Err(AppError::Other(format!(
                "{name} isn't a PDF or a text file, so it can't be attached."
            )));
        }
    };
    let (text, truncated) = cut(text);
    Ok(Attachment {
        name: name.to_string(),
        kind: "text".into(),
        size,
        text,
        pages: None,
        truncated,
        unpinned: false,
        mention: None,
        path: None,
    })
}

/// Reads a file sent from the interface as base64.
pub fn read_base64(name: &str, data: &str) -> AppResult<Attachment> {
    read(name, &decode(name, data)?)
}

/// The bytes of a file sent as base64 or a data URL.
pub fn decode(name: &str, data: &str) -> AppResult<Vec<u8>> {
    let data = data.split_once("base64,").map(|(_, d)| d).unwrap_or(data);
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| AppError::Other(format!("{name} arrived damaged: {e}")))
}

fn attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// Said ahead of a mentioned recipe. Its text is written for a guided run,
/// which has stages to save and a work surface that a chat doesn't.
const RECIPE_NOTE: &str = "The person asked you to follow this recipe in this chat. It is guidance, not a guided run: work through its steps with them here, and leave out any tool it names that you don't have.";

/// Why the text stops, for a file that was cut.
fn cut_note(a: &Attachment) -> String {
    match &a.path {
        Some(path) if a.kind == "text" => {
            let lines = a.text.lines().count();
            let next = lines + 1;
            let have = if lines == 0 {
                "The file didn't fit here.".to_string()
            } else {
                format!("Only lines 1 to {lines} fit here.")
            };
            format!("[{have} If you have read_file, read on in `{path}` from offset {next}.]")
        }
        _ if a.mention.is_some() => {
            "[It goes on; only the start fits here. Say so if the answer may be in the rest.]"
                .into()
        }
        _ => {
            format!("[The file goes on; only its first {MAX_CHARS} characters are included.]")
        }
    }
}

/// What the model reads for a message with files: each file in a `<file>`
/// block (a mentioned folder or recipe in its own), then what the person typed.
pub fn render(attachments: &[Attachment], content: &str) -> String {
    if attachments.is_empty() {
        return content.to_string();
    }
    let mut out = String::new();
    for a in attachments {
        let tag = match a.kind.as_str() {
            "folder" => "folder",
            "recipe" => "recipe",
            _ => "file",
        };
        out.push_str(&format!("<{tag}"));
        if tag != "folder" {
            out.push_str(&format!(" name=\"{}\"", attr(&a.name)));
        }
        if let Some(path) = &a.path {
            out.push_str(&format!(" path=\"{}\"", attr(path)));
        }
        if let Some(p) = a.pages {
            out.push_str(&format!(" pages=\"{p}\""));
        }
        out.push_str(">\n");
        match tag {
            "folder" => out.push_str("What is in this folder, by name. Files are not included.\n"),
            "recipe" => out.push_str(&format!("{RECIPE_NOTE}\n\n")),
            _ => {}
        }
        out.push_str(a.text.trim_end());
        if a.truncated {
            out.push_str(&format!("\n{}", cut_note(a)));
        }
        out.push_str(&format!("\n</{tag}>\n\n"));
    }
    if content.trim().is_empty() {
        out.push_str("(The person sent these files without a message.)");
    } else {
        out.push_str(content);
    }
    out
}

/// Checks the files on a message before it is saved.
pub fn check(attachments: &[Attachment]) -> AppResult<()> {
    if attachments.len() > MAX_FILES {
        return Err(AppError::Other(format!(
            "Attach at most {MAX_FILES} files to one message."
        )));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A one-page PDF that says `line`, with a correct cross-reference table.
    pub fn pdf(line: &str) -> Vec<u8> {
        let stream = format!("BT /F1 18 Tf 72 720 Td ({line}) Tj ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn reads_text_and_code() {
        let a = read("notes.md", "# Plan\r\nShip it\r\n".as_bytes()).unwrap();
        assert_eq!(a.kind, "text");
        assert_eq!(a.text, "# Plan\nShip it\n");
        assert!(!a.truncated);
        let a = read("Makefile", b"all:\n\tcargo build\n").unwrap();
        assert_eq!(a.kind, "text");
        // Latin-1 in a known text type is read, not refused.
        let a = read("old.csv", b"caf\xe9,1\n").unwrap();
        assert!(a.text.starts_with("caf"));
    }

    #[test]
    fn refuses_binary_files() {
        let err = read("photo.heic", &[0, 1, 2, 3, 0xff])
            .unwrap_err()
            .to_string();
        assert!(err.contains("isn't a PDF or a text file"), "{err}");
    }

    #[test]
    fn reads_a_pdf_page_by_page() {
        let a = read("report.pdf", &pdf("Quarterly revenue grew")).unwrap();
        assert_eq!(a.kind, "pdf");
        assert_eq!(a.pages, Some(1));
        assert!(a.text.contains("[Page 1]"), "{}", a.text);
        assert!(a.text.contains("Quarterly revenue grew"), "{}", a.text);
    }

    #[test]
    fn a_broken_pdf_is_an_error_not_a_crash() {
        let err = read("bad.pdf", b"%PDF-1.4\nnonsense")
            .unwrap_err()
            .to_string();
        assert!(err.contains("couldn't be read"), "{err}");
    }

    #[test]
    fn cuts_long_files_and_says_so() {
        let long = "a".repeat(MAX_CHARS + 10);
        let a = read("big.txt", long.as_bytes()).unwrap();
        assert!(a.truncated);
        assert_eq!(a.text.len(), MAX_CHARS);
        assert!(render(&[a], "sum up").contains("only its first"));
    }

    #[test]
    fn renders_files_before_the_message() {
        let a = read("a \"b\".txt", b"hello").unwrap();
        let wire = render(&[a], "What does it say?");
        assert!(
            wire.starts_with("<file name=\"a &quot;b&quot;.txt\">\nhello\n</file>"),
            "{wire}"
        );
        assert!(wire.ends_with("What does it say?"));
        let b = read("x.txt", b"x").unwrap();
        assert!(render(&[b], "  ").contains("without a message"));
        assert_eq!(render(&[], "plain"), "plain");
    }

    #[test]
    fn decodes_data_urls() {
        let a = read_base64("x.txt", "data:text/plain;base64,aGk=").unwrap();
        assert_eq!(a.text, "hi");
        assert!(read_base64("x.txt", "%%%").is_err());
    }
}
