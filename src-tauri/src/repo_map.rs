//! A compact sketch of the workspace: a directory tree plus top-level
//! signatures, capped so an 8B–32B model can orient on the first step
//! without the map crowding out the conversation. No embeddings and no
//! external parsers — signatures are line heuristics.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::context;
use crate::ignore::{self, Rules};

const MAX_FILES: usize = 400;
const MAX_DIRS: usize = 250;
const MAX_DEPTH: usize = 8;
const MAX_SYMBOLS: usize = 20;
const READ_LIMIT: usize = 48 * 1024;
const SIGNATURE_CHARS: usize = 140;
const TRUNCATED: &str = "… [repo map truncated]";

/// Characters of map to attach for a context window. About an eighth of the
/// input budget, and never more than 8_000, so a larger window gets a richer
/// map while a small one keeps the conversation.
pub fn char_budget(num_ctx: u32) -> usize {
    let tokens = context::input_budget(num_ctx) as usize;
    let chars = tokens.saturating_mul(4) / 8;
    chars.clamp(1, 8_000)
}

/// Builds the map for `root`, or `None` when the folder is missing, empty, or
/// contains nothing we are willing to show.
pub fn render(root: &Path, max_chars: usize) -> Option<String> {
    if max_chars == 0 {
        return None;
    }
    let scan = scan(root)?;
    if scan.files.is_empty() {
        return None;
    }
    let with_symbols = lines(&scan.files, true);
    let symbol_text = with_symbols.join("\n");
    if !scan.partial && symbol_text.chars().count() <= max_chars {
        return Some(symbol_text);
    }
    let names_only = lines(&scan.files, false);
    let chosen = if symbol_text.chars().count() > max_chars {
        &names_only
    } else {
        &with_symbols
    };
    let text = cap_lines(chosen, max_chars);
    if text.is_empty() { None } else { Some(text) }
}

struct FileRec {
    rel: String,
    symbols: Vec<String>,
}

struct Scan {
    root: PathBuf,
    rules: Rules,
    files: Vec<FileRec>,
    partial: bool,
    dirs: usize,
}

fn scan(root: &Path) -> Option<Scan> {
    let root = root.canonicalize().ok()?;
    if !root.is_dir() {
        return None;
    }
    let mut scan = Scan {
        root: root.clone(),
        rules: Rules::default(),
        files: Vec::new(),
        partial: false,
        dirs: 0,
    };
    walk(&mut scan, root, 0);
    scan.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Some(scan)
}

fn walk(scan: &mut Scan, dir: PathBuf, depth: usize) {
    if scan.dirs >= MAX_DIRS || scan.files.len() >= MAX_FILES {
        scan.partial = true;
        return;
    }
    scan.dirs += 1;
    let rel_dir = if dir == scan.root {
        String::new()
    } else {
        ignore::rel_path(&scan.root, &dir)
    };
    let mark = scan.rules.add_dir(&dir, &rel_dir);
    let mut entries: Vec<_> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.filter_map(Result::ok).collect(),
        Err(_) => {
            scan.rules.truncate(mark);
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if scan.files.len() >= MAX_FILES {
            scan.partial = true;
            break;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ft = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            if skip_dir(&name) || is_hidden(&name) {
                continue;
            }
            let rel = ignore::rel_path(&scan.root, &path);
            if scan.rules.ignored(&rel, true) {
                continue;
            }
            if depth + 1 >= MAX_DEPTH {
                scan.partial = true;
                continue;
            }
            walk(scan, path, depth + 1);
            continue;
        }
        if !ft.is_file() || skip_file(&name) {
            continue;
        }
        let rel = ignore::rel_path(&scan.root, &path);
        if scan.rules.ignored(&rel, false) {
            continue;
        }
        let symbols = match read_head(&path) {
            Head::Binary => continue,
            Head::Text(text) => symbols_in(&name, &text),
            Head::Skip => Vec::new(),
        };
        scan.files.push(FileRec { rel, symbols });
    }
    scan.rules.truncate(mark);
}

enum Head {
    Text(String),
    /// NUL in the head, or a known binary extension that we still opened.
    Binary,
    /// Not source, or unreadable: list the name and skip signatures.
    Skip,
}

fn read_head(path: &Path) -> Head {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Head::Skip;
    };
    if source_lang(name).is_none() {
        return Head::Skip;
    }
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Head::Skip,
    };
    let mut buf = vec![0u8; READ_LIMIT];
    let n = match file.read(&mut buf) {
        Ok(n) => n,
        Err(_) => return Head::Skip,
    };
    buf.truncate(n);
    if buf.contains(&0) {
        return Head::Binary;
    }
    match String::from_utf8(buf) {
        Ok(text) => Head::Text(text),
        Err(_) => Head::Skip,
    }
}

pub(crate) fn skip_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".next"
            | "out"
            | "coverage"
            | "__pycache__"
            | ".venv"
            | "venv"
            | "vendor"
            | ".turbo"
            | ".cache"
            | ".idea"
            | "Pods"
            | ".svn"
            | "bower_components"
    )
}

pub(crate) fn is_hidden(name: &str) -> bool {
    name.starts_with('.') && name != ".github"
}

pub(crate) fn skip_file(name: &str) -> bool {
    name.starts_with('.') || lockfile(name) || binary_ext(name) || sensitive(name)
}

fn lockfile(name: &str) -> bool {
    matches!(
        name,
        "Cargo.lock"
            | "package-lock.json"
            | "yarn.lock"
            | "pnpm-lock.yaml"
            | "bun.lock"
            | "bun.lockb"
            | "Gemfile.lock"
            | "poetry.lock"
            | "composer.lock"
            | "Pipfile.lock"
            | "uv.lock"
            | "go.sum"
            | "npm-shrinkwrap.json"
            | "Podfile.lock"
            | "packages.lock.json"
            | "shrinkwrap.yaml"
    )
}

fn binary_ext(name: &str) -> bool {
    let Some(ext) = ext_of(name) else {
        return false;
    };
    matches!(
        ext,
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "ico"
            | "icns"
            | "pdf"
            | "zip"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "7z"
            | "rar"
            | "wasm"
            | "exe"
            | "dll"
            | "so"
            | "dylib"
            | "a"
            | "o"
            | "bin"
            | "class"
            | "jar"
            | "war"
            | "mp3"
            | "mp4"
            | "mov"
            | "avi"
            | "webm"
            | "wav"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "eot"
            | "sqlite"
            | "db"
            | "lockb"
            | "pyc"
            | "pyo"
            | "rlib"
            | "rmeta"
            | "pdb"
    )
}

fn sensitive(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".pem")
        || lower.ends_with(".p12")
        || lower.ends_with(".pfx")
        || lower.ends_with(".key")
        || lower.contains("id_rsa")
}

fn ext_of(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, ext)| ext)
}

#[derive(Clone, Copy)]
enum Lang {
    Rust,
    Ts,
    Python,
    Go,
    Java,
    Kotlin,
    CSharp,
    Ruby,
    Swift,
}

fn source_lang(name: &str) -> Option<Lang> {
    match ext_of(name)? {
        "rs" => Some(Lang::Rust),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" => Some(Lang::Ts),
        "py" => Some(Lang::Python),
        "go" => Some(Lang::Go),
        "java" => Some(Lang::Java),
        "kt" | "kts" => Some(Lang::Kotlin),
        "cs" => Some(Lang::CSharp),
        "rb" => Some(Lang::Ruby),
        "swift" => Some(Lang::Swift),
        _ => None,
    }
}

fn symbols_in(name: &str, text: &str) -> Vec<String> {
    let Some(lang) = source_lang(name) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        if out.len() >= MAX_SYMBOLS {
            break;
        }
        if line.starts_with(char::is_whitespace) || line.is_empty() {
            continue;
        }
        if is_signature(lang, line) {
            out.push(clip_sig(line));
        }
    }
    out
}

fn is_signature(lang: Lang, line: &str) -> bool {
    match lang {
        Lang::Rust => rust_item(line),
        Lang::Ts => ts_item(line),
        Lang::Python => {
            line.starts_with("def ") || line.starts_with("async def ") || line.starts_with("class ")
        }
        Lang::Go => go_item(line),
        Lang::Java => java_item(line),
        Lang::Kotlin => kotlin_item(line),
        Lang::CSharp => csharp_item(line),
        Lang::Ruby => {
            line.starts_with("def ") || line.starts_with("class ") || line.starts_with("module ")
        }
        Lang::Swift => swift_item(line),
    }
}

fn rust_item(line: &str) -> bool {
    let Some(rest) = after_pub(line) else {
        return false;
    };
    let rest = strip_rust_qualifiers(rest);
    starts_with_name(rest, "fn ")
        || starts_with_name(rest, "struct ")
        || starts_with_name(rest, "enum ")
        || starts_with_name(rest, "trait ")
}

fn after_pub(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("pub(") {
        let end = rest.find(')')?;
        Some(rest[end + 1..].trim_start())
    } else {
        line.strip_prefix("pub ").map(str::trim_start)
    }
}

fn strip_rust_qualifiers(mut rest: &str) -> &str {
    loop {
        let next = rest
            .strip_prefix("async ")
            .or_else(|| rest.strip_prefix("const "))
            .or_else(|| rest.strip_prefix("unsafe "));
        match next {
            Some(n) => rest = n.trim_start(),
            None => return rest,
        }
    }
}

fn ts_item(line: &str) -> bool {
    if !(line.starts_with("export ") || line.starts_with("export default ")) {
        return false;
    }
    let rest = line.strip_prefix("export ").unwrap_or(line).trim_start();
    let rest = rest.strip_prefix("default ").unwrap_or(rest).trim_start();
    let rest = rest.strip_prefix("declare ").unwrap_or(rest).trim_start();
    let rest = rest.strip_prefix("async ").unwrap_or(rest).trim_start();
    starts_with_name(rest, "function ")
        || starts_with_name(rest, "class ")
        || starts_with_name(rest, "interface ")
        || starts_with_name(rest, "type ")
        || starts_with_name(rest, "const ")
        || starts_with_name(rest, "enum ")
}

fn go_item(line: &str) -> bool {
    if let Some(rest) = line.strip_prefix("func ") {
        return rest.starts_with(|c: char| c == '(' || c == '_' || c.is_ascii_alphabetic());
    }
    line.strip_prefix("type ")
        .is_some_and(|rest| rest.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic()))
}

fn java_item(line: &str) -> bool {
    if !line.starts_with("public ") {
        return false;
    }
    let rest = strip_prefixes(
        line,
        &["public ", "static ", "final ", "abstract ", "sealed "],
    );
    starts_with_name(rest, "class ")
        || starts_with_name(rest, "interface ")
        || starts_with_name(rest, "enum ")
        || starts_with_name(rest, "record ")
}

fn kotlin_item(line: &str) -> bool {
    let rest = strip_prefixes(
        line,
        &[
            "public ",
            "internal ",
            "open ",
            "data ",
            "sealed ",
            "abstract ",
        ],
    );
    starts_with_name(rest, "class ")
        || starts_with_name(rest, "interface ")
        || starts_with_name(rest, "object ")
        || starts_with_name(rest, "fun ")
}

fn csharp_item(line: &str) -> bool {
    if !line.starts_with("public ") {
        return false;
    }
    let rest = strip_prefixes(
        line,
        &[
            "public ",
            "static ",
            "sealed ",
            "abstract ",
            "partial ",
            "internal ",
        ],
    );
    starts_with_name(rest, "class ")
        || starts_with_name(rest, "interface ")
        || starts_with_name(rest, "record ")
        || starts_with_name(rest, "enum ")
        || starts_with_name(rest, "struct ")
}

fn swift_item(line: &str) -> bool {
    let rest = strip_prefixes(line, &["public ", "open ", "internal "]);
    starts_with_name(rest, "func ")
        || starts_with_name(rest, "class ")
        || starts_with_name(rest, "struct ")
        || starts_with_name(rest, "enum ")
        || starts_with_name(rest, "protocol ")
}

fn strip_prefixes<'a>(mut rest: &'a str, prefixes: &[&str]) -> &'a str {
    loop {
        let mut advanced = false;
        for prefix in prefixes {
            if let Some(next) = rest.strip_prefix(prefix) {
                rest = next.trim_start();
                advanced = true;
                break;
            }
        }
        if !advanced {
            return rest;
        }
    }
}

fn starts_with_name(rest: &str, keyword: &str) -> bool {
    let Some(after) = rest.strip_prefix(keyword) else {
        return false;
    };
    after
        .trim_start()
        .starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
}

fn clip_sig(line: &str) -> String {
    let line = line.trim();
    let end = line.find('{').unwrap_or(line.len());
    let mut sig = line[..end].trim().to_string();
    if let Some(i) = sig.find(" where ") {
        sig.truncate(i);
        sig = sig.trim_end().to_string();
    }
    if sig.chars().count() > SIGNATURE_CHARS {
        sig = format!(
            "{}…",
            sig.chars().take(SIGNATURE_CHARS - 1).collect::<String>()
        );
    }
    sig
}

fn lines(files: &[FileRec], symbols: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    for file in files {
        let mut parts = file.rel.split('/');
        let name = parts.next_back().unwrap_or(file.rel.as_str());
        let dirs: Vec<&str> = parts.collect();
        let shared = stack
            .iter()
            .zip(dirs.iter())
            .take_while(|(have, want)| have == want)
            .count();
        stack.truncate(shared);
        while stack.len() < dirs.len() {
            let i = stack.len();
            stack.push(dirs[i].to_string());
            out.push(format!("{}{}/", "  ".repeat(i), dirs[i]));
        }
        out.push(format!("{}{name}", "  ".repeat(dirs.len())));
        if symbols {
            for sig in &file.symbols {
                out.push(format!("{}{sig}", "  ".repeat(dirs.len() + 1)));
            }
        }
    }
    out
}

fn cap_lines(lines: &[String], max_chars: usize) -> String {
    let marker_len = TRUNCATED.chars().count();
    if max_chars <= marker_len {
        return TRUNCATED.chars().take(max_chars).collect();
    }
    let body = lines.join("\n");
    if body.chars().count() + 1 + marker_len <= max_chars {
        return format!("{body}\n{TRUNCATED}");
    }
    let room = max_chars - marker_len - 1;
    let mut acc = String::new();
    for line in lines {
        let next = acc.chars().count() + if acc.is_empty() { 0 } else { 1 } + line.chars().count();
        if next > room {
            break;
        }
        if !acc.is_empty() {
            acc.push('\n');
        }
        acc.push_str(line);
    }
    if acc.is_empty() {
        return TRUNCATED.chars().take(max_chars).collect();
    }
    format!("{acc}\n{TRUNCATED}")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("oh-map-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, rel: &str, text: &str) {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn budget_scales_with_the_window_and_caps() {
        let tiny = char_budget(512);
        let mid = char_budget(8192);
        let big = char_budget(131_072);
        assert!(tiny < mid);
        assert!(mid < 8_000);
        assert_eq!(big, 8_000);
        assert!(tiny >= 1);
        assert_eq!(char_budget(8192), 3_072);
    }

    #[test]
    fn empty_and_missing_dirs_yield_no_map() {
        let tmp = Tmp::new();
        assert!(render(&tmp.0, 4_000).is_none());
        assert!(render(Path::new("/no/such/openharness-map"), 4_000).is_none());
        assert!(render(&tmp.0, 0).is_none());
    }

    #[test]
    fn gitignore_and_junk_dirs_are_skipped() {
        let tmp = Tmp::new();
        tmp.write(".gitignore", "secret/\n*.log\n");
        tmp.write(
            "src/lib.rs",
            "pub struct Widget {\n    n: u32,\n}\npub fn visible() {}\nfn private() {}\n",
        );
        tmp.write("secret/hidden.rs", "pub fn hidden() {}\n");
        tmp.write("debug.log", "pub fn noise() {}\n");
        tmp.write("node_modules/pkg/index.js", "export function buried() {}\n");
        tmp.write("target/debug/lib.rs", "pub fn from_target() {}\n");
        tmp.write("dist/app.js", "export function built() {}\n");
        tmp.write("build/out.rs", "pub fn built_rs() {}\n");
        tmp.write(".git/config", "pub fn git() {}\n");
        let map = render(&tmp.0, 8_000).unwrap();
        assert!(map.contains("pub struct Widget"), "{map}");
        assert!(map.contains("pub fn visible"), "{map}");
        assert!(map.contains("src/"), "{map}");
        assert!(!map.contains("private"), "{map}");
        assert!(!map.contains("hidden"), "{map}");
        assert!(!map.contains("noise"), "{map}");
        assert!(!map.contains("buried"), "{map}");
        assert!(!map.contains("from_target"), "{map}");
        assert!(!map.contains("built"), "{map}");
        assert!(!map.contains("node_modules"), "{map}");
        assert!(!map.contains(".git"), "{map}");
    }

    #[test]
    fn extracts_signatures_across_languages() {
        let tmp = Tmp::new();
        tmp.write(
            "src/lib.rs",
            "pub async fn run() {}\npub(crate) enum Kind {}\npub trait Tool {}\n    pub fn nested() {}\n",
        );
        tmp.write(
            "web/api.ts",
            "export function load() {}\nexport class Store {}\nexport interface Row {}\nexport type Id = string;\nexport const LIMIT = 3;\nexport { other };\n",
        );
        tmp.write(
            "scripts/job.py",
            "class Job:\n    def inner(self):\n        pass\n\ndef main():\n    pass\nasync def fetch():\n    pass\n",
        );
        tmp.write(
            "cmd/main.go",
            "func main() {}\nfunc (s *Server) Listen() {}\ntype Server struct {}\ntype Reader interface {}\n",
        );
        let map = render(&tmp.0, 8_000).unwrap();
        assert!(map.contains("pub async fn run()"), "{map}");
        assert!(map.contains("pub(crate) enum Kind"), "{map}");
        assert!(map.contains("pub trait Tool"), "{map}");
        assert!(!map.contains("nested"), "{map}");
        assert!(map.contains("export function load()"), "{map}");
        assert!(map.contains("export class Store"), "{map}");
        assert!(map.contains("export interface Row"), "{map}");
        assert!(map.contains("export type Id = string;"), "{map}");
        assert!(map.contains("export const LIMIT = 3;"), "{map}");
        assert!(!map.contains("other"), "{map}");
        assert!(map.contains("class Job:"), "{map}");
        assert!(map.contains("def main():"), "{map}");
        assert!(map.contains("async def fetch():"), "{map}");
        assert!(!map.contains("inner"), "{map}");
        assert!(map.contains("func main()"), "{map}");
        assert!(map.contains("func (s *Server) Listen()"), "{map}");
        assert!(map.contains("type Server struct"), "{map}");
        assert!(map.contains("type Reader interface"), "{map}");
    }

    #[test]
    fn extracts_a_few_more_languages() {
        let tmp = Tmp::new();
        tmp.write("App.java", "public class App {}\npublic interface Api {}\n");
        tmp.write("App.kt", "data class User(val n: Int)\nfun greet() {}\n");
        tmp.write("App.cs", "public record Person {}\n");
        tmp.write(
            "app.rb",
            "class App\nend\nmodule Tools\nend\ndef run\nend\n",
        );
        tmp.write(
            "App.swift",
            "public struct Box {}\npublic protocol Draw {}\n",
        );
        let map = render(&tmp.0, 8_000).unwrap();
        assert!(map.contains("public class App"), "{map}");
        assert!(map.contains("public interface Api"), "{map}");
        assert!(map.contains("data class User"), "{map}");
        assert!(map.contains("fun greet()"), "{map}");
        assert!(map.contains("public record Person"), "{map}");
        assert!(map.contains("class App"), "{map}");
        assert!(map.contains("module Tools"), "{map}");
        assert!(map.contains("def run"), "{map}");
        assert!(map.contains("public struct Box"), "{map}");
        assert!(map.contains("public protocol Draw"), "{map}");
    }

    #[test]
    fn skips_binaries_and_lockfiles() {
        let tmp = Tmp::new();
        tmp.write("src/lib.rs", "pub struct Kept {}\n");
        tmp.write("src/blob.rs", "pub struct FromBinary {}\n\0more");
        tmp.write("logo.png", "not really a png but pub struct Picture {}");
        tmp.write(
            "package-lock.json",
            "{\"name\":\"x\",\"export function nope() {}\"}",
        );
        tmp.write("Cargo.lock", "pub struct Lock {}\n");
        tmp.write("README.md", "# Hello\n");
        tmp.write("keys/server.pem", "-----BEGIN-----\n");
        let map = render(&tmp.0, 8_000).unwrap();
        assert!(map.contains("pub struct Kept"), "{map}");
        assert!(map.contains("README.md"), "{map}");
        assert!(!map.contains("FromBinary"), "{map}");
        assert!(!map.contains("blob.rs"), "{map}");
        assert!(!map.contains("logo.png"), "{map}");
        assert!(!map.contains("package-lock"), "{map}");
        assert!(!map.contains("Cargo.lock"), "{map}");
        assert!(!map.contains("server.pem"), "{map}");
        assert!(!map.contains("Picture"), "{map}");
    }

    #[test]
    fn caps_a_huge_tree() {
        let tmp = Tmp::new();
        for i in 0..80 {
            let sigs = (0..12)
                .map(|n| format!("pub fn file{i}_item{n}() {{}}"))
                .collect::<Vec<_>>()
                .join("\n");
            tmp.write(&format!("pkg{i}/lib.rs"), &sigs);
        }
        let map = render(&tmp.0, 500).unwrap();
        assert!(map.chars().count() <= 500, "{}", map.chars().count());
        assert!(map.contains(TRUNCATED), "{map}");
        assert!(!map.contains("file79_item11"), "{map}");
    }

    #[test]
    fn stops_on_a_wide_repo_without_reading_forever() {
        let tmp = Tmp::new();
        for i in 0..(MAX_FILES + 40) {
            tmp.write(&format!("f{i:04}.rs"), "pub fn item() {}\n");
        }
        let map = render(&tmp.0, 80_000).unwrap();
        assert!(map.contains(TRUNCATED), "{map}");
        assert!(map.contains("pub fn item()"), "{map}");
        let listed = map.matches("pub fn item()").count();
        assert!(listed <= MAX_FILES, "{listed}");
        assert!(listed < MAX_FILES + 40);
    }
}
