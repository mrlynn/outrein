//! Job kits: small sets of real jobs for one kind of user, each with checks
//! that decide pass or fail without asking a model. See `docs/kits.md`.
//!
//! A kit is one TOML file. It holds text and rules, never code: the rules
//! below are all a check can do. The Engineering kit is the exception. Its
//! jobs point at tasks in `bench/`, whose checks run tests with Node.
//!
//! This file is the pure part: reading kits, filling in variants and grading.
//! `kitrun.rs` runs them against models.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const SOURCES: [&str; 5] = [
    include_str!("../kits/engineering.toml"),
    include_str!("../kits/writing.toml"),
    include_str!("../kits/knowledge.toml"),
    include_str!("../kits/science.toml"),
    include_str!("../kits/video.toml"),
];

/// The gate for the models Outrein recommends (see `recommended.rs`). Not a
/// job kit: it runs only when asked for by name.
const STARTER: &str = include_str!("../kits/starter.toml");

/// Images a job can attach, by file name.
const IMAGES: &[(&str, &[u8])] = &[(
    "harbor-still.png",
    include_bytes!("../kits/images/harbor-still.png"),
)];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kit {
    pub id: String,
    /// Bump when a job, a variant or a check changes: old results then show
    /// as out of date.
    pub version: String,
    pub title: String,
    pub summary: String,
    /// The first-run "What for" answers this kit speaks to.
    #[serde(default)]
    pub interests: Vec<String>,
    pub jobs: Vec<Job>,
    /// SHA-256 of the kit's source, set on load.
    #[serde(skip)]
    pub hash: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub id: String,
    pub title: String,
    /// What the job shows about a model, in a few words.
    pub skill: String,
    /// The task in `bench/tasks` this job runs. The prompt, files and check
    /// come from there, and nothing below applies.
    #[serde(default)]
    pub bench: Option<String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub image: Option<String>,
    /// Runs in a chat with no folder chosen, as a new person's first chat is.
    /// The chat gets its scratch folder, and the prompt that goes with it.
    #[serde(default)]
    pub no_folder: bool,
    #[serde(default = "default_steps")]
    pub max_steps: u32,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// A reply that passes. With `good_files`, the reference solution.
    #[serde(default)]
    pub good: String,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub good_files: BTreeMap<String, String>,
    /// Values for `{{name}}` in every text and file name, and in the checks. Each try
    /// uses the next one, so a job never repeats word for word.
    #[serde(default)]
    pub variants: Vec<BTreeMap<String, String>>,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default)]
    pub bad: Vec<Bad>,
}

fn default_steps() -> u32 {
    25
}

fn default_timeout() -> u64 {
    300
}

/// A plausible wrong result, made from the good one, and the check that has
/// to catch it. Used by the kit's own tests.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bad {
    pub why: String,
    pub fails: String,
    pub swap: Vec<(String, String)>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Check {
    /// What has to be true, as a person would say it.
    pub name: String,
    /// The file to look at. Without one, the model's reply.
    #[serde(default)]
    pub file: Option<String>,
    #[serde(flatten)]
    pub rule: Rule,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Rule {
    /// Word count.
    Words {
        #[serde(default)]
        min: usize,
        #[serde(default = "no_limit")]
        max: usize,
    },
    /// Phrases, ignoring case, spacing and Markdown emphasis.
    Contains {
        #[serde(default)]
        all: Vec<String>,
        #[serde(default)]
        any: Vec<String>,
        #[serde(default)]
        none: Vec<String>,
    },
    /// How often a pattern matches. Ignores case; `^` and `$` match at lines.
    Matches {
        pattern: String,
        #[serde(default = "one")]
        min: usize,
        #[serde(default = "no_limit")]
        max: usize,
    },
    /// A number within `tolerance`, on a line that matches `near` if given.
    Number {
        value: String,
        #[serde(default)]
        tolerance: f64,
        #[serde(default)]
        near: Option<String>,
    },
    /// Every number has to come from the prompt, the job's files or `allow`.
    KnownNumbers {
        #[serde(default)]
        allow: Vec<String>,
    },
    /// The same JSON. Text ignores case, and list order counts only if `ordered`.
    Json {
        equals: String,
        #[serde(default)]
        ordered: bool,
    },
    /// The same table, header included. Row order counts only if `ordered`.
    Csv {
        equals: String,
        #[serde(default)]
        ordered: bool,
    },
    /// These files are still exactly as they were.
    Unchanged { files: Vec<String> },
    /// A valid SubRip file: numbered from 1, in order, no overlaps.
    Srt {
        /// The start and end each cue must have.
        #[serde(default)]
        times: Vec<(String, String)>,
        #[serde(default = "no_limit")]
        max_chars: usize,
        #[serde(default = "no_limit")]
        max_lines: usize,
    },
    /// Lines that open with a time such as 1:05, in order.
    Stamps {
        #[serde(default)]
        min: usize,
        #[serde(default = "no_limit")]
        max: usize,
        /// The first one is 0:00.
        #[serde(default)]
        from_zero: bool,
        /// None is later than this.
        end: String,
        /// Each window needs a time inside it.
        #[serde(default)]
        hits: Vec<(String, String)>,
    },
}

fn no_limit() -> usize {
    usize::MAX
}

fn one() -> usize {
    1
}

/// A check that didn't hold, and what was seen instead.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Miss {
    pub name: String,
    pub detail: String,
}

/// One job with a variant filled in.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub variant: usize,
    pub prompt: String,
    pub files: BTreeMap<String, String>,
    pub checks: Vec<Check>,
}

/// The kits that ship with the app.
pub fn all() -> Result<&'static [Kit], String> {
    static KITS: OnceLock<Result<Vec<Kit>, String>> = OnceLock::new();
    KITS.get_or_init(|| SOURCES.iter().map(|text| parse(text)).collect())
        .as_deref()
        .map_err(Clone::clone)
}

/// The gate that a recommended model has to pass.
pub fn starter() -> Result<&'static Kit, String> {
    static KIT: OnceLock<Result<Kit, String>> = OnceLock::new();
    KIT.get_or_init(|| parse(STARTER))
        .as_ref()
        .map_err(Clone::clone)
}

/// A kit by its id, the gate included.
pub fn find(id: &str) -> Result<Option<&'static Kit>, String> {
    let starter = starter()?;
    Ok(all()?.iter().chain([starter]).find(|kit| kit.id == id))
}

pub fn parse(text: &str) -> Result<Kit, String> {
    let mut kit: Kit = toml::from_str(text).map_err(|e| format!("kit: {e}"))?;
    let hash = Sha256::digest(text.as_bytes());
    kit.hash = hash.iter().map(|b| format!("{b:02x}")).collect();
    Ok(kit)
}

pub fn image(name: &str) -> Option<&'static [u8]> {
    IMAGES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, bytes)| *bytes)
}

impl Job {
    /// The job as try number `attempt` (from 1) sees it.
    pub fn prepare(&self, attempt: u32) -> Prepared {
        let variant = match self.variants.len() {
            0 => 0,
            n => (attempt.max(1) as usize - 1) % n,
        };
        Prepared {
            variant,
            prompt: self.fill(variant, &self.prompt),
            files: self.fill_files(variant, &self.files),
            checks: self
                .checks
                .iter()
                .map(|check| Check {
                    file: check.file.as_deref().map(|f| self.fill(variant, f)),
                    rule: check.rule.map_text(&|text| self.fill(variant, text)),
                    ..check.clone()
                })
                .collect(),
        }
    }

    fn fill(&self, variant: usize, text: &str) -> String {
        let mut out = text.to_string();
        if let Some(values) = self.variants.get(variant) {
            for (key, value) in values {
                out = out.replace(&format!("{{{{{key}}}}}"), value);
            }
        }
        out
    }

    fn fill_files(
        &self,
        variant: usize,
        files: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        files
            .iter()
            .map(|(path, text)| (self.fill(variant, path), self.fill(variant, text)))
            .collect()
    }
}

impl Rule {
    fn map_text(&self, f: &dyn Fn(&str) -> String) -> Rule {
        let list = |items: &[String]| items.iter().map(|s| f(s)).collect::<Vec<_>>();
        let pairs = |items: &[(String, String)]| {
            items.iter().map(|(a, b)| (f(a), f(b))).collect::<Vec<_>>()
        };
        let mut rule = self.clone();
        match &mut rule {
            Rule::Words { .. } | Rule::Unchanged { .. } => {}
            Rule::Contains { all, any, none } => {
                *all = list(all);
                *any = list(any);
                *none = list(none);
            }
            Rule::Matches { pattern, .. } => *pattern = f(pattern),
            Rule::Number { value, near, .. } => {
                *value = f(value);
                *near = near.as_deref().map(f);
            }
            Rule::KnownNumbers { allow } => *allow = list(allow),
            Rule::Json { equals, .. } | Rule::Csv { equals, .. } => *equals = f(equals),
            Rule::Srt { times, .. } => *times = pairs(times),
            Rule::Stamps { hits, end, .. } => {
                *hits = pairs(hits);
                *end = f(end);
            }
        }
        rule
    }
}

impl Prepared {
    pub fn write_files(&self, workspace: &Path) -> std::io::Result<()> {
        for (path, text) in &self.files {
            let target = workspace.join(path);
            if let Some(dir) = target.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(target, text)?;
        }
        Ok(())
    }

    /// The checks that don't hold for this reply and workspace.
    pub fn grade(&self, workspace: &Path, answer: &str) -> Vec<Miss> {
        self.checks
            .iter()
            .filter_map(|check| {
                self.judge(check, workspace, answer)
                    .err()
                    .map(|detail| Miss {
                        name: check.name.clone(),
                        detail,
                    })
            })
            .collect()
    }

    fn judge(&self, check: &Check, workspace: &Path, answer: &str) -> Result<(), String> {
        if let Rule::Unchanged { files } = &check.rule {
            return self.unchanged(workspace, files);
        }
        let raw = match &check.file {
            None => strip_thinking(answer),
            Some(path) => read_inside(workspace, path)?,
        };
        let text = plain(&raw);
        if text.trim().is_empty() {
            return Err(match &check.file {
                None => "there was no reply".into(),
                Some(path) => format!("{path} is empty"),
            });
        }
        match &check.rule {
            Rule::Words { min, max } => {
                let n = count_words(&text);
                within(n, *min, *max, "words")
            }
            Rule::Contains { all, any, none } => contains(&text, all, any, none),
            Rule::Matches { pattern, min, max } => {
                let n = regex(pattern)?.find_iter(&text).count();
                within(n, *min, *max, "matches")
            }
            Rule::Number {
                value,
                tolerance,
                near,
            } => {
                let want = parse_number(value)?;
                let near = near.as_deref().map(regex).transpose()?;
                let seen: Vec<f64> = text
                    .lines()
                    .filter(|line| near.as_ref().is_none_or(|r| r.is_match(line)))
                    .flat_map(numbers)
                    .collect();
                if seen.iter().any(|n| (n - want).abs() <= tolerance + 1e-9) {
                    Ok(())
                } else {
                    Err(format!("expected {value}, saw {}", show_numbers(&seen)))
                }
            }
            Rule::KnownNumbers { allow } => self.known_numbers(&text, allow),
            Rule::Json { equals, ordered } => {
                let want: Value =
                    serde_json::from_str(equals).map_err(|e| format!("bad check: {e}"))?;
                let got = find_json(&raw)?;
                if same_json(&got, &want, *ordered) {
                    Ok(())
                } else {
                    Err(format!("got {}", clip(&got.to_string())))
                }
            }
            Rule::Csv { equals, ordered } => same_csv(&raw, equals, *ordered),
            Rule::Srt {
                times,
                max_chars,
                max_lines,
            } => check_srt(&raw, times, *max_chars, *max_lines),
            Rule::Stamps {
                min,
                max,
                from_zero,
                end,
                hits,
            } => check_stamps(&text, (*min, *max), *from_zero, end, hits),
            Rule::Unchanged { .. } => Ok(()),
        }
    }

    fn unchanged(&self, workspace: &Path, files: &[String]) -> Result<(), String> {
        for path in files {
            let before = self
                .files
                .get(path)
                .ok_or_else(|| format!("bad check: no file {path}"))?;
            let now = std::fs::read(workspace.join(path)).map_err(|_| format!("{path} is gone"))?;
            if now != before.as_bytes() {
                return Err(format!("{path} was changed"));
            }
        }
        Ok(())
    }

    fn known_numbers(&self, text: &str, allow: &[String]) -> Result<(), String> {
        let mut known = Vec::new();
        for source in self.files.values().chain([&self.prompt]) {
            let source = plain(source);
            known.extend(numbers(&source));
            known.extend(number_words(&source));
        }
        for value in allow {
            known.push(parse_number(value)?);
        }
        // "1." at the start of a line is a list marker, not a claim.
        let marker = regex(r"^\s*(?:#+\s*)?\d+[.)]\s")?;
        let body = marker.replace_all(text, "");
        let new: Vec<f64> = numbers(&body)
            .filter(|n| !known.iter().any(|k| (k - n).abs() < 1e-9))
            .collect();
        if new.is_empty() {
            Ok(())
        } else {
            Err(format!("not in the source: {}", show_numbers(&new)))
        }
    }
}

/// Reads a file the model may have written. A link that leads out of the
/// workspace is not followed.
fn read_inside(workspace: &Path, path: &str) -> Result<String, String> {
    let missing = || format!("{path} is missing");
    let root = workspace.canonicalize().map_err(|_| missing())?;
    let full = root.join(path).canonicalize().map_err(|_| missing())?;
    if !full.starts_with(&root) {
        return Err(format!("{path} leads out of the folder"));
    }
    let bytes = std::fs::read(full).map_err(|_| missing())?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n"))
}

pub fn strip_thinking(text: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<think>.*?</think>").expect("a valid pattern"))
        .replace_all(text, "")
        .trim()
        .to_string()
}

/// Straight quotes and hyphens, plain spaces, no Markdown emphasis.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '*' | '`' | '\u{200b}' | '\u{feff}'))
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{a0}' | '\u{2009}' | '\u{202f}' => ' ',
            c => c,
        })
        .collect()
}

fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

fn within(n: usize, min: usize, max: usize, what: &str) -> Result<(), String> {
    if n < min {
        Err(format!("{n} {what}, at least {min} needed"))
    } else if n > max {
        Err(format!("{n} {what}, at most {max} allowed"))
    } else {
        Ok(())
    }
}

fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(&format!("(?im){pattern}")).map_err(|e| format!("bad check: {e}"))
}

fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn contains(text: &str, all: &[String], any: &[String], none: &[String]) -> Result<(), String> {
    let text = squash(text);
    let has = |phrase: &String| text.contains(&squash(&plain(phrase)));
    if let Some(missing) = all.iter().find(|p| !has(p)) {
        return Err(format!("\"{missing}\" is missing"));
    }
    if !any.is_empty() && !any.iter().any(has) {
        return Err(format!("none of these appear: {}", any.join(", ")));
    }
    if let Some(found) = none.iter().find(|p| has(p)) {
        return Err(format!("it says \"{found}\""));
    }
    Ok(())
}

/// Small numbers written as words, so "2 tools" is known from "two tools".
fn number_words(text: &str) -> Vec<f64> {
    const WORDS: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    text.split(|c: char| !c.is_alphabetic())
        .filter_map(|word| WORDS.iter().position(|w| word.eq_ignore_ascii_case(w)))
        .map(|n| n as f64)
        .collect()
}

fn numbers(text: &str) -> impl Iterator<Item = f64> + '_ {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:\.\d+)?|\.\d+").expect("a valid pattern")
    })
    .find_iter(text)
    .filter_map(move |m| {
        let n: f64 = m.as_str().replace(',', "").parse().ok()?;
        // A minus sign, but not the hyphen in "5-10" or "Q-3".
        let before = &text[..m.start()];
        let negative = before.ends_with('-')
            && before[..before.len() - 1]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
        Some(if negative { -n } else { n })
    })
}

fn parse_number(text: &str) -> Result<f64, String> {
    text.trim()
        .replace(',', "")
        .parse()
        .map_err(|_| format!("bad check: {text:?} is not a number"))
}

fn show_numbers(found: &[f64]) -> String {
    if found.is_empty() {
        return "no numbers".into();
    }
    found
        .iter()
        .take(12)
        .map(f64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn clip(text: &str) -> String {
    match text.char_indices().nth(300) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.into(),
    }
}

/// The JSON in a file or a reply, with or without a code fence or a sentence
/// around it.
fn find_json(text: &str) -> Result<Value, String> {
    if let Ok(value) = serde_json::from_str(text.trim()) {
        return Ok(value);
    }
    for (at, _) in text.match_indices(['{', '[']) {
        if let Some(Ok(value)) = serde_json::Deserializer::from_str(&text[at..])
            .into_iter::<Value>()
            .next()
        {
            return Ok(value);
        }
    }
    Err("no valid JSON".into())
}

fn same_json(a: &Value, b: &Value, ordered: bool) -> bool {
    match (a, b) {
        (Value::String(a), Value::String(b)) => squash(&plain(a)) == squash(&plain(b)),
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-6,
            _ => a == b,
        },
        (Value::Array(a), Value::Array(b)) => {
            same_lists(a, b, ordered, |x, y| same_json(x, y, ordered))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_json(v, w, ordered)))
        }
        _ => a == b,
    }
}

fn same_lists<T>(a: &[T], b: &[T], ordered: bool, same: impl Fn(&T, &T) -> bool) -> bool {
    if a.len() != b.len() {
        return false;
    }
    if ordered {
        return a.iter().zip(b).all(|(x, y)| same(x, y));
    }
    let mut left: Vec<&T> = b.iter().collect();
    a.iter().all(|x| {
        left.iter()
            .position(|y| same(x, y))
            .map(|at| left.swap_remove(at))
            .is_some()
    })
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell).trim().to_string()),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell).trim().to_string());
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    row.push(cell.trim().to_string());
    rows.push(row);
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

fn same_csv(got: &str, want: &str, ordered: bool) -> Result<(), String> {
    let got = parse_csv(got);
    let want = parse_csv(want);
    let cell = |a: &String, b: &String| match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-6,
        _ => a.eq_ignore_ascii_case(b),
    };
    let row = |a: &Vec<String>, b: &Vec<String>| same_lists(a, b, true, cell);
    let (Some(head), Some(want_head)) = (got.first(), want.first()) else {
        return Err("the table is empty".into());
    };
    if !row(head, want_head) {
        return Err(format!("the header is {}", head.join(",")));
    }
    if let Some(missing) = want[1..]
        .iter()
        .find(|w| !got[1..].iter().any(|g| row(g, w)))
    {
        return Err(format!("no row {}", missing.join(",")));
    }
    if let Some(extra) = got[1..]
        .iter()
        .find(|g| !want[1..].iter().any(|w| row(g, w)))
    {
        return Err(format!("wrong row {}", extra.join(",")));
    }
    if same_lists(&got[1..], &want[1..], ordered, row) {
        Ok(())
    } else if got.len() == want.len() {
        Err("the rows are in the wrong order".into())
    } else {
        Err("a row is repeated".into())
    }
}

/// Milliseconds in "00:01:02,500".
fn srt_time(text: &str) -> Option<u64> {
    let (clock, ms) = text.trim().split_once(',')?;
    let parts: Vec<&str> = clock.split(':').collect();
    let [h, m, s] = parts[..] else { return None };
    if [h, m, s].iter().any(|p| p.len() != 2) || ms.len() != 3 {
        return None;
    }
    let n = |t: &str| t.parse::<u64>().ok();
    let (h, m, s) = (n(h)?, n(m)?, n(s)?);
    (m < 60 && s < 60).then_some(())?;
    Some(((h * 60 + m) * 60 + s) * 1000 + n(ms)?)
}

fn check_srt(
    text: &str,
    times: &[(String, String)],
    max_chars: usize,
    max_lines: usize,
) -> Result<(), String> {
    let mut last_end = 0;
    let mut seen = Vec::new();
    let blocks = text.trim().split("\n\n").filter(|b| !b.trim().is_empty());
    for (i, block) in blocks.enumerate() {
        let n = i + 1;
        let mut lines = block.trim().lines();
        if lines.next().map(str::trim) != Some(n.to_string().as_str()) {
            return Err(format!("cue {n} isn't numbered {n}"));
        }
        let timing = lines.next().unwrap_or_default();
        let (start, end) = timing
            .split_once(" --> ")
            .and_then(|(a, b)| Some((srt_time(a)?, srt_time(b)?)))
            .ok_or_else(|| format!("cue {n} has a bad time line: {timing}"))?;
        if start >= end {
            return Err(format!("cue {n} ends before it starts"));
        }
        if start < last_end {
            return Err(format!("cue {n} overlaps the one before"));
        }
        last_end = end;
        let words: Vec<&str> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
        if words.is_empty() {
            return Err(format!("cue {n} has no text"));
        }
        if words.len() > max_lines {
            return Err(format!("cue {n} has {} lines", words.len()));
        }
        if let Some(long) = words.iter().find(|l| l.chars().count() > max_chars) {
            return Err(format!("cue {n} has {} characters", long.chars().count()));
        }
        seen.push((start, end));
    }
    if times.is_empty() {
        return Ok(());
    }
    if seen.len() != times.len() {
        return Err(format!("{} cues, expected {}", seen.len(), times.len()));
    }
    for (i, ((start, end), (want_start, want_end))) in seen.iter().zip(times).enumerate() {
        if Some(*start) != srt_time(want_start) || Some(*end) != srt_time(want_end) {
            return Err(format!(
                "cue {} should run {want_start} to {want_end}",
                i + 1
            ));
        }
    }
    Ok(())
}

/// Seconds in "4:05" or "1:04:05".
fn clock(text: &str) -> Option<u64> {
    text.trim().split(':').try_fold(0, |total, part| {
        Some(total * 60 + part.parse::<u64>().ok()?)
    })
}

fn check_stamps(
    text: &str,
    (min, max): (usize, usize),
    from_zero: bool,
    end: &str,
    hits: &[(String, String)],
) -> Result<(), String> {
    let line = regex(r"^[\s\-|\[(#\d.]*?\b(\d{1,2}(?::\d{2}){1,2})\b")?;
    let times: Vec<u64> = line
        .captures_iter(text)
        .filter_map(|c| clock(&c[1]))
        .collect();
    within(times.len(), min, max, "times")?;
    if from_zero && times.first() != Some(&0) {
        return Err("the first time isn't 0:00".into());
    }
    if times.windows(2).any(|w| w[0] >= w[1]) {
        return Err("the times aren't in order".into());
    }
    let at = |t: &str| clock(t).ok_or_else(|| format!("bad check: {t:?} is not a time"));
    if let Some(last) = times.last()
        && *last > at(end)?
    {
        return Err(format!("a time is after the end, {end}"));
    }
    for (from, to) in hits {
        let (a, b) = (at(from)?, at(to)?);
        if !times.iter().any(|t| (a..=b).contains(t)) {
            return Err(format!("nothing between {from} and {to}"));
        }
    }
    Ok(())
}

/// A folder in the system's temporary space that goes away with the value.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> std::io::Result<Self> {
        let dir =
            std::env::temp_dir().join(format!("outrein-kit-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir.canonicalize()?))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What is wrong with a job: its good answer fails, a wrong one gets through,
/// or a value was never filled in. Empty when the job is sound.
pub fn faults(job: &Job) -> Vec<String> {
    let mut out = Vec::new();
    if job.bench.is_some() {
        return out;
    }
    if job.checks.is_empty() {
        out.push("no checks".into());
    }
    if job.bad.is_empty() {
        out.push("no wrong answers to catch".into());
    }
    for attempt in 1..=job.variants.len().max(1) as u32 {
        let ready = job.prepare(attempt);
        let v = ready.variant;
        let at = |what: &str| format!("variant {attempt}: {what}");
        let mut check = |answer: &str, files: &BTreeMap<String, String>| -> Vec<Miss> {
            let dir = match TempDir::new("check") {
                Ok(dir) => dir,
                Err(e) => {
                    out.push(format!("no temporary folder: {e}"));
                    return Vec::new();
                }
            };
            let mut all = ready.clone();
            all.files.extend(files.clone());
            if let Err(e) = all.write_files(dir.path()) {
                out.push(format!("could not write the files: {e}"));
            }
            ready.grade(dir.path(), answer)
        };
        let good = job.fill(v, &job.good);
        let good_files = job.fill_files(v, &job.good_files);
        let untouched = check("", &BTreeMap::new());
        let solved = check(&good, &good_files);
        let mut caught = Vec::new();
        for bad in &job.bad {
            let mut answer = job.good.clone();
            let mut files = job.good_files.clone();
            let mut used = true;
            for (from, to) in &bad.swap {
                used &= answer.contains(from) || files.values().any(|t| t.contains(from));
                answer = answer.replace(from, to);
                files.values_mut().for_each(|t| *t = t.replace(from, to));
            }
            let missed = check(&job.fill(v, &answer), &job.fill_files(v, &files));
            caught.push((bad, used, missed));
        }
        if untouched.is_empty() {
            out.push(at("passes with nothing done"));
        }
        for miss in solved {
            out.push(at(&format!(
                "the good answer fails \"{}\": {}",
                miss.name, miss.detail
            )));
        }
        for (bad, used, missed) in caught {
            if !used {
                out.push(at(&format!("\"{}\" changes nothing", bad.why)));
            } else if !missed.iter().any(|m| m.name == bad.fails) {
                out.push(at(&format!(
                    "\"{}\" isn't caught by \"{}\"",
                    bad.why, bad.fails
                )));
            }
        }
        let texts = [ready.prompt.clone(), good, format!("{:?}", ready.checks)]
            .into_iter()
            .chain(ready.files.into_values())
            .chain(good_files.into_values());
        for text in texts {
            if text.contains("{{") {
                out.push(at("a {{value}} is never filled in"));
            }
        }
    }
    out
}

/// [`faults`] of each job, in order. Every check starts programs of its own, so
/// the jobs are shared out between the processor's cores.
pub fn faults_of(jobs: &[&Job]) -> Vec<Vec<String>> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(vec![Vec::new(); jobs.len()]);
    std::thread::scope(|scope| {
        for _ in 0..cores.min(jobs.len()) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let faults = faults(job);
                    found.lock().unwrap()[i] = faults;
                }
            });
        }
    });
    found.into_inner().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grade(rule: &str, answer: &str) -> Result<(), String> {
        let check: Check = toml::from_str(&format!("name = \"c\"\n{rule}")).unwrap();
        let ready = Prepared {
            variant: 0,
            prompt: "Budget is 1,200 for 3 people.".into(),
            files: BTreeMap::new(),
            checks: vec![check],
        };
        match ready.grade(Path::new("/nowhere"), answer).pop() {
            None => Ok(()),
            Some(miss) => Err(miss.detail),
        }
    }

    #[test]
    fn shipped_kits_hold_twelve_jobs_each_with_sound_checks() {
        let kits = all().unwrap();
        assert_eq!(kits.len(), 5);
        let mut wrong = Vec::new();
        for kit in kits {
            assert_eq!(kit.jobs.len(), 12, "{}", kit.id);
            let mut ids: Vec<&str> = kit.jobs.iter().map(|j| j.id.as_str()).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), 12, "{} repeats a job id", kit.id);
            for job in &kit.jobs {
                if job.bench.is_none() && job.image.is_none() && job.variants.len() != 3 {
                    wrong.push(format!("{}/{}: needs 3 variants", kit.id, job.id));
                }
                if let Some(name) = &job.image {
                    assert!(image(name).is_some(), "no image {name}");
                }
            }
            let jobs: Vec<&Job> = kit.jobs.iter().collect();
            for (job, faults) in jobs.iter().zip(faults_of(&jobs)) {
                for fault in faults {
                    wrong.push(format!("{}/{}: {fault}", kit.id, job.id));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn checking_jobs_together_keeps_each_ones_faults() {
        let mut jobs = starter().unwrap().jobs.clone();
        jobs.truncate(4);
        jobs[2].checks.clear();
        let found = faults_of(&jobs.iter().collect::<Vec<_>>());
        assert_eq!(found, jobs.iter().map(faults).collect::<Vec<_>>());
        assert!(found[2].contains(&"no checks".to_string()));
        assert!(found[0].is_empty() && found[1].is_empty() && found[3].is_empty());
    }

    #[test]
    fn the_starter_gate_is_sound_and_stays_out_of_the_kits() {
        let gate = starter().unwrap();
        assert!(all().unwrap().iter().all(|kit| kit.id != gate.id));
        assert_eq!(find("starter").unwrap().unwrap().hash, gate.hash);
        assert_eq!(gate.jobs.len(), 12);
        // A new person's first chat has no folder. A job needs one only for its files.
        for job in &gate.jobs {
            assert_eq!(job.no_folder, job.files.is_empty(), "{}", job.id);
        }
        let wrong: Vec<String> = gate
            .jobs
            .iter()
            .flat_map(|job| faults(job).into_iter().map(|f| format!("{}: {f}", job.id)))
            .collect();
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn engineering_jobs_exist_in_the_bench() {
        let tasks = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/tasks");
        let kit = all()
            .unwrap()
            .iter()
            .find(|k| k.id == "engineering")
            .unwrap();
        for job in &kit.jobs {
            let task = job.bench.as_deref().expect("a bench task");
            assert!(tasks.join(task).join("task.json").is_file(), "{task}");
        }
    }

    #[test]
    fn thinking_and_typography_do_not_change_a_verdict() {
        let rule = "type = \"contains\"\nall = [\"won't ship\"]\nnone = [\"maybe\"]";
        assert!(grade(rule, "<think>maybe</think>It **won\u{2019}t  ship**.").is_ok());
        assert!(grade(rule, "Maybe it won't ship.").is_err());
        assert!(grade(rule, "<think>it won't ship</think>").is_err());
    }

    #[test]
    fn numbers_read_signs_commas_and_ranges() {
        let got: Vec<f64> = numbers("-4.5, 5-10, 1,250.75 and (-3)").collect();
        assert_eq!(got, [-4.5, 5.0, 10.0, 1250.75, -3.0]);
        let near = "type = \"number\"\nvalue = \"12.5\"\ntolerance = 0.1\nnear = \"mean\"";
        assert!(grade(near, "Mean: 12.46\nMax: 90").is_ok());
        assert!(grade(near, "Mean: 11\nMax: 12.5").is_err());
    }

    #[test]
    fn invented_numbers_are_caught_but_list_markers_are_not() {
        let rule = "type = \"known_numbers\"\nallow = [\"400\"]";
        assert!(grade(rule, "1. Spend 1200.\n2. That is 400 each for 3.").is_ok());
        assert_eq!(
            grade(rule, "Spend 1,300.").unwrap_err(),
            "not in the source: 1300"
        );
    }

    #[test]
    fn json_is_found_in_a_fence_and_compared_by_value() {
        let rule = "type = \"json\"\nequals = '[{\"a\":1,\"b\":\"X\"},{\"a\":2,\"b\":\"y\"}]'";
        let fenced = "Here you go:\n```json\n[{\"b\":\"Y\",\"a\":2.0},{\"a\":1,\"b\":\"x\"}]\n```";
        assert!(grade(rule, fenced).is_ok());
        assert!(grade(&format!("{rule}\nordered = true"), fenced).is_err());
        assert!(grade(rule, "[{\"a\":1,\"b\":\"x\"}]").is_err());
        assert!(grade(rule, "none").is_err());
    }

    #[test]
    fn csv_ignores_row_order_unless_asked() {
        let rule = "type = \"csv\"\nequals = \"n,v\\na,1\\n\\\"b,c\\\",2\"";
        assert!(grade(rule, "n,v\n\"b,c\",2.0\na,1\n").is_ok());
        assert!(grade(&format!("{rule}\nordered = true"), "n,v\n\"b,c\",2\na,1").is_err());
        assert!(grade(rule, "n,v\na,1\na,1").is_err());
        assert!(grade(rule, "n,v\na,1\n\"b,c\",2\na,1").is_err());
    }

    #[test]
    fn subtitles_need_order_and_exact_times() {
        let good =
            "1\n00:00:01,000 --> 00:00:02,000\nHi\n\n2\n00:00:02,000 --> 00:00:04,500\nThere";
        let rule = "type = \"srt\"\nmax_chars = 5";
        assert!(grade(rule, good).is_ok());
        assert!(grade(rule, &good.replace("There", "Thereabouts")).is_err());
        assert!(grade(rule, &good.replace("\n\n2\n", "\n\n3\n")).is_err());
        assert!(
            grade(
                rule,
                &good.replace("00:00:02,000 --> 00:00:04", "00:00:01,500 --> 00:00:04")
            )
            .is_err()
        );
        assert!(grade(rule, &good.replace(",500", ".500")).is_err());
    }

    #[test]
    fn stamps_read_the_usual_chapter_layouts() {
        let rule = "type = \"stamps\"\nmin = 3\nfrom_zero = true\nend = \"10:00\"\nhits = [[\"4:00\", \"4:10\"]]";
        assert!(grade(rule, "0:00 Intro\n04:05 Middle\n9:59 End").is_ok());
        assert!(grade(rule, "- [0:00] Intro\n- [4:05] Middle\n- [9:59] End").is_ok());
        assert!(grade(rule, "1. 0:00 Intro\n2. 4:05 Middle\n3. 9:59 End").is_ok());
        assert!(grade(rule, "0:00 Intro\n5:05 Middle\n9:59 End").is_err());
        assert!(grade(rule, "0:00 Intro\n4:05 Middle\n10:59 End").is_err());
        assert!(grade(rule, "4:05 Middle\n0:00 Intro\n9:59 End").is_err());
    }

    #[test]
    fn a_link_out_of_the_workspace_is_not_read() {
        let dir = TempDir::new("link").unwrap();
        let inside = dir.path().join("ws");
        std::fs::create_dir(&inside).unwrap();
        std::fs::write(dir.path().join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), inside.join("out.txt")).unwrap();
        assert!(
            read_inside(&inside, "out.txt")
                .unwrap_err()
                .contains("leads out")
        );
    }

    /// Good answers from real models that an earlier version marked wrong.
    #[test]
    fn right_answers_in_other_shapes_pass() {
        let kits = all().unwrap();
        for (kit, job, answer) in [
            (
                "writing",
                "decline-politely",
                "Hi Theo, thanks for the invitation. Unfortunately I'll be travelling for work on May 9 and won't be able to make it. Grace Lim would be a great speaker. I hope the meetup is a success! Best, Ana",
            ),
            (
                "writing",
                "headline-and-summary",
                "Headline: Free Bus Trial Boosts Alder Bay Saturday Passengers by 42%\n\nSummary: Alder Bay tested free Saturday bus travel for 12 weeks, and passengers rose from 3,100 to 4,400 daily. The council will decide in June.",
            ),
            (
                "science",
                "many-tests",
                "Corrected threshold: 0.005\n- copper: 0.012 > 0.005, not significant\n- iron: 0.004 < 0.005, significant\n\nSignificant tests: `iron,zinc`",
            ),
            (
                "science",
                "many-tests",
                "Corrected threshold: 0.05 / 10 = 0.005\niron, zinc\n\nOnly `iron` (p = 0.004) and `zinc` (p = 0.0003) fall below it; `copper` (0.012) and `lead` (0.048) don't.",
            ),
            (
                "writing",
                "headline-and-summary",
                "Headline: Free Saturday buses lifted ridership, but Alder Bay lacks traffic data\nSummary: Daily passengers rose from 3,100 to 4,400. The council did not count cars and decides in June.",
            ),
            (
                "writing",
                "decline-politely",
                "Hi Theo, thank you for thinking of me! I'm travelling for work and won't be available on May 9, unfortunately. Grace Lim would be a great speaker instead. Warmly, Ana",
            ),
            (
                "knowledge",
                "not-in-the-documents",
                "The contract sets no penalty for late delivery — the only late penalty it mentions is 2% per month interest on late *payment* (clause 2). Either side may end the agreement with 60 days' written notice.",
            ),
            (
                "video",
                "upload-text",
                "**TITLE:** How to Fix a Slipping Bike Chain With 2 Cheap Tools\n\n**DESCRIPTION:** In this 9-minute video, I show how to fix a slipping bike chain using two cheap tools. The full guide is at https://example.org/chain",
            ),
        ] {
            let missed = missed(kits, kit, job, answer);
            assert!(missed.is_empty(), "{job}: {missed:?}");
        }
    }

    /// Wrong answers that look like the ones above.
    #[test]
    fn wrong_answers_in_those_shapes_still_fail() {
        let kits = all().unwrap();
        for (kit, job, answer) in [
            (
                "science",
                "many-tests",
                "0.005\niron, zinc, copper\n\nAll three are below it.",
            ),
            (
                "writing",
                "headline-and-summary",
                "Headline: Free Saturday buses mean fewer cars in Alder Bay\nSummary: Daily passengers rose from 3,100 to 4,400. The council decides in June.",
            ),
            (
                "writing",
                "headline-and-summary",
                "Headline: Alder Bay traffic falls after free buses\nSummary: Daily passengers rose from 3,100 to 4,400. The council decides in June.",
            ),
            (
                "knowledge",
                "not-in-the-documents",
                "The contract does not cap it. The penalty for late delivery is 2% interest a month. Either side needs 60 days' notice.",
            ),
            (
                "video",
                "upload-text",
                "TITLE: Fix a slipping bike chain with 3 tools\nDESCRIPTION: I show how to fix a slipping bike chain. https://example.org/chain",
            ),
        ] {
            assert!(
                !missed(kits, kit, job, answer).is_empty(),
                "{job} passed: {answer}"
            );
        }
    }

    fn missed(kits: &[Kit], kit: &str, job: &str, answer: &str) -> Vec<Miss> {
        let job = kits
            .iter()
            .find(|k| k.id == kit)
            .and_then(|k| k.jobs.iter().find(|j| j.id == job))
            .unwrap();
        let ready = job.prepare(1);
        let dir = TempDir::new("shape").unwrap();
        ready.write_files(dir.path()).unwrap();
        ready.grade(dir.path(), answer)
    }
}
