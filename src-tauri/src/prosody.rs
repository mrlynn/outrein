//! Deterministic English prosody: syllables, stress, meter and rhyme.
//!
//! Counts come from an embedded CMU Pronouncing Dictionary, with a
//! vowel-cluster fallback for names and other out-of-vocabulary words.
//! The model is never asked to count; it calls [`analyze_meter`].

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

const CMUDICT_GZ: &[u8] = include_bytes!("../prosody/cmudict.dict.gz");

/// One spoken word: how many beats, and which of them are stressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordScan {
    pub text: String,
    pub syllables: u8,
    /// `true` when that syllable carries primary or secondary stress.
    pub stress: Vec<bool>,
    pub oov: bool,
}

/// One line of verse, ready for a meter strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineScan {
    pub text: String,
    pub syllables: u8,
    /// Unstressed / stressed per syllable, in order.
    pub beats: Vec<bool>,
    /// `ok`, `close` or `off`.
    pub status: String,
    /// Plain-English rhythm note. Never a bare count for the person to compare.
    pub hint: String,
    pub oov_words: Vec<String>,
    pub words: Vec<WordScan>,
}

/// Rhyme of a stanza or of neighbouring line endings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RhymeScan {
    pub scheme: String,
    pub status: String,
    pub hint: String,
}

/// Full report for a set of lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterReport {
    pub detected_form: String,
    pub lines: Vec<LineScan>,
    pub rhyme: RhymeScan,
    /// Visual summary for the side pane: on-beat, close, or off.
    pub overall: String,
    pub hint: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeInput {
    pub lines: Vec<String>,
    #[serde(default)]
    pub target_pattern: Option<Vec<u8>>,
    #[serde(default)]
    pub target_rhyme: Option<String>,
    #[serde(default)]
    pub form: Option<String>,
}

struct Dict {
    words: HashMap<String, Vec<String>>,
}

/// Decompress the dictionary before a scan takes the database lock.
pub fn warm() {
    let _ = dict();
}

const MAX_SCAN_LINES: usize = 80;
const MAX_SCAN_CHARS: usize = 500;
const SCAN_BUDGET: Duration = Duration::from_secs(8);

fn capped_line(line: &str) -> String {
    let trimmed = line.trim();
    if trimmed.chars().count() <= MAX_SCAN_CHARS {
        return trimmed.to_string();
    }
    trimmed.chars().take(MAX_SCAN_CHARS).collect()
}

fn dict() -> &'static Dict {
    static DICT: OnceLock<Dict> = OnceLock::new();
    DICT.get_or_init(|| {
        let mut gz = GzDecoder::new(CMUDICT_GZ);
        let mut text = String::new();
        gz.read_to_string(&mut text)
            .expect("embedded CMU dictionary decompresses");
        let mut words = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(";;;") {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(raw) = parts.next() else { continue };
            let phones: Vec<String> = parts.map(str::to_string).collect();
            if phones.is_empty() {
                continue;
            }
            let key = strip_variant(raw).to_ascii_lowercase();
            words.entry(key).or_insert(phones);
        }
        Dict { words }
    })
}

fn strip_variant(word: &str) -> &str {
    match word.rfind('(') {
        Some(i) if word.ends_with(')') => &word[..i],
        _ => word,
    }
}

fn is_vowel_phone(phone: &str) -> bool {
    phone
        .chars()
        .next()
        .is_some_and(|c| matches!(c, 'A' | 'E' | 'I' | 'O' | 'U'))
}

fn phone_stressed(phone: &str) -> bool {
    phone.ends_with('1') || phone.ends_with('2')
}

/// Scan one word. Dictionary first, then the out-of-vocabulary fallback.
pub fn scan_word(raw: &str) -> WordScan {
    let text = raw.to_string();
    let key = normalize_word(raw);
    if key.is_empty() {
        return WordScan {
            text,
            syllables: 0,
            stress: Vec::new(),
            oov: false,
        };
    }
    if let Some(phones) = dict().words.get(&key) {
        let mut stress = Vec::new();
        for p in phones {
            if is_vowel_phone(p) {
                stress.push(phone_stressed(p));
            }
        }
        if stress.is_empty() {
            stress.push(false);
        }
        poetic_reduce(&key, &mut stress);
        return WordScan {
            text,
            syllables: stress.len() as u8,
            stress,
            oov: false,
        };
    }
    let (syllables, stress) = oov_scan(&key);
    WordScan {
        text,
        syllables,
        stress,
        oov: true,
    }
}

/// Hymn and ballad meter often shortens these words by one beat.
fn poetic_reduce(word: &str, stress: &mut Vec<bool>) {
    if stress.len() < 2 {
        return;
    }
    const REDUCE: &[&str] = &[
        "hour", "hours", "fire", "fires", "prayer", "prayers", "flower", "flowers", "toward",
        "towards", "heaven", "heavens", "even", "being", "poem", "poet", "quiet", "diary", "lion",
        "trial", "royal", "cruel", "jewel",
    ];
    if REDUCE.contains(&word) {
        stress.pop();
    }
}

fn normalize_word(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphabetic() || *c == '\'')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Vowel-cluster count with silent-e, -ed and -es adjustments.
fn oov_scan(word: &str) -> (u8, Vec<bool>) {
    let letters: Vec<char> = word.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return (1, vec![true]);
    }
    let mut n = 0u8;
    let mut prev_vowel = false;
    for (i, c) in letters.iter().enumerate() {
        let vowel = is_vowel_letter(*c, i, &letters);
        if vowel && !prev_vowel {
            n = n.saturating_add(1);
        }
        prev_vowel = vowel;
    }
    if n == 0 {
        n = 1;
    }
    // Silent e at the end of a longer word: "love", "hope".
    if letters.len() > 2 && letters.last() == Some(&'e') && n > 1 {
        let before = letters[letters.len() - 2];
        if !is_vowel_letter(before, letters.len() - 2, &letters) {
            n -= 1;
        }
    }
    // Past tense -ed is usually silent unless the stem ends in t or d.
    if letters.len() > 3 && letters.ends_with(&['e', 'd']) && n > 1 {
        let stem_end = letters[letters.len() - 3];
        if stem_end != 't' && stem_end != 'd' {
            n -= 1;
        }
    }
    n = n.max(1);
    // Iambic default for unknown words: unstressed, then stressed, repeating.
    let mut stress = Vec::with_capacity(n as usize);
    for i in 0..n {
        stress.push(i % 2 == 1 || n == 1);
    }
    (n, stress)
}

fn is_vowel_letter(c: char, i: usize, letters: &[char]) -> bool {
    match c {
        'a' | 'e' | 'i' | 'o' | 'u' => true,
        'y' => i > 0 && !matches!(letters.get(i - 1), Some('a' | 'e' | 'i' | 'o' | 'u')),
        _ => false,
    }
}

fn words_in_line(line: &str) -> Vec<String> {
    line.split(|c: char| c.is_whitespace() || matches!(c, '—' | '–' | '/' | '|'))
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphabetic() && c != '\''))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Scan one line into beats.
pub fn scan_line(line: &str) -> (Vec<WordScan>, Vec<bool>, Vec<String>) {
    let mut words = Vec::new();
    let mut beats = Vec::new();
    let mut oov = Vec::new();
    for w in words_in_line(line) {
        let scan = scan_word(&w);
        if scan.oov {
            oov.push(scan.text.clone());
        }
        beats.extend(scan.stress.iter().copied());
        words.push(scan);
    }
    (words, beats, oov)
}

fn form_pattern(form: &str) -> Option<Vec<u8>> {
    match form {
        "common_meter" | "ballad" => Some(vec![8, 6, 8, 6]),
        "quatrain" => Some(vec![8, 8, 8, 8]),
        "free_verse" => None,
        _ => Some(vec![8, 6, 8, 6]),
    }
}

fn default_rhyme(form: &str) -> &'static str {
    match form {
        "ballad" => "ABCB",
        "quatrain" => "ABAB",
        "free_verse" => "",
        _ => "ABCB",
    }
}

fn target_for_line(pattern: &[u8], index: usize, offset: usize) -> u8 {
    if pattern.is_empty() {
        0
    } else {
        pattern[(index + offset) % pattern.len()]
    }
}

/// Split a tool payload into verse lines. Models often send a stanza as one
/// string, or leave blank lines between stanzas; either used to throw the
/// 8/6 mapping off.
pub fn normalize_lines(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        for part in line.split('\n') {
            let trimmed = capped_line(part);
            if !trimmed.is_empty() {
                out.push(trimmed);
            }
            if out.len() >= MAX_SCAN_LINES {
                return out;
            }
        }
    }
    out
}

fn pattern_offset(counts: &[u8], pattern: &[u8]) -> usize {
    if pattern.len() < 2 || counts.is_empty() {
        return 0;
    }
    let mut best = 0usize;
    let mut best_score = i32::MAX;
    for offset in 0..pattern.len() {
        let mut score = 0i32;
        for (i, &got) in counts.iter().enumerate() {
            let want = target_for_line(pattern, i, offset) as i16;
            score += (got as i16 - want).abs() as i32;
        }
        if score < best_score {
            best_score = score;
            best = offset;
        }
    }
    best
}

fn is_iambic(beats: &[bool]) -> bool {
    beats
        .iter()
        .enumerate()
        .all(|(i, stressed)| *stressed == (i % 2 == 1))
}

fn initial_trochee(beats: &[bool]) -> bool {
    beats.len() >= 2
        && beats[0]
        && !beats[1]
        && beats
            .iter()
            .enumerate()
            .skip(2)
            .all(|(i, stressed)| *stressed == (i % 2 == 1))
}

fn feminine_ending(beats: &[bool], target: u8) -> bool {
    target > 0
        && beats.len() as u8 == target + 1
        && beats.last() == Some(&false)
        && (is_iambic(&beats[..beats.len() - 1]) || initial_trochee(&beats[..beats.len() - 1]))
}

fn line_status(beats: &[bool], target: u8) -> (String, String) {
    if target == 0 {
        return (
            "ok".into(),
            "Free verse: the strip shows the beats as they fall.".into(),
        );
    }
    if feminine_ending(beats, target) {
        return (
            "close".into(),
            "This line ends on an extra light beat, which the form allows.".into(),
        );
    }
    let got = beats.len() as i16;
    let want = target as i16;
    let delta = got - want;
    // Length against the form is the check the person sees. Stress is drawn
    // on the strip; English verse often turns a foot without leaving the form.
    if delta == 0 {
        if initial_trochee(beats) {
            (
                "close".into(),
                "This line opens on a turned foot, which the form allows.".into(),
            )
        } else {
            ("ok".into(), "This line sits on the beat.".into())
        }
    } else if delta == 1 {
        ("close".into(), "One extra beat near the end.".into())
    } else if delta == -1 {
        ("close".into(), "One beat short of the line.".into())
    } else if delta.abs() == 2 {
        (
            "off".into(),
            if delta > 0 {
                "This line runs long for the form.".into()
            } else {
                "This line runs short for the form.".into()
            },
        )
    } else {
        (
            "off".into(),
            "This line is off the pattern for the form.".into(),
        )
    }
}

fn rhyme_key(word: &str) -> String {
    let key = normalize_word(word);
    if let Some(phones) = dict().words.get(&key) {
        let mut tail = Vec::new();
        let mut seen_vowel = false;
        for p in phones.iter().rev() {
            tail.push(p.trim_end_matches(|c: char| c.is_ascii_digit()).to_string());
            if is_vowel_phone(p) {
                seen_vowel = true;
                break;
            }
        }
        if seen_vowel {
            tail.reverse();
            return tail.join(" ");
        }
    }
    // Fallback: last vowel cluster plus the letters after it.
    let letters: String = key.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let chars: Vec<char> = letters.chars().collect();
    let mut i = chars.len();
    while i > 0 && !matches!(chars[i - 1], 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
        i -= 1;
    }
    while i > 0 && matches!(chars[i - 1], 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
        i -= 1;
    }
    chars[i..].iter().collect()
}

fn last_word(line: &str) -> String {
    words_in_line(line).pop().unwrap_or_default()
}

fn rhymes(a: &str, b: &str) -> bool {
    let ka = rhyme_key(a);
    let kb = rhyme_key(b);
    !ka.is_empty() && ka == kb
}

fn rhyme_report(lines: &[String], scheme: &str) -> RhymeScan {
    if scheme.is_empty() || lines.len() < 2 {
        return RhymeScan {
            scheme: scheme.to_string(),
            status: "ok".into(),
            hint: "No rhyme scheme is set for this form.".into(),
        };
    }
    let letters: Vec<char> = scheme.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return RhymeScan {
            scheme: scheme.to_string(),
            status: "ok".into(),
            hint: "No rhyme scheme is set for this form.".into(),
        };
    }
    let mut groups: HashMap<char, Vec<usize>> = HashMap::new();
    for (i, _) in lines.iter().enumerate() {
        let letter = letters[i % letters.len()].to_ascii_uppercase();
        groups.entry(letter).or_default().push(i);
    }
    let mut misses = 0usize;
    let mut checked = 0usize;
    for indexes in groups.values() {
        if indexes.len() < 2 {
            continue;
        }
        let first = last_word(&lines[indexes[0]]);
        for &j in &indexes[1..] {
            checked += 1;
            if !rhymes(&first, &last_word(&lines[j])) {
                misses += 1;
            }
        }
    }
    if checked == 0 {
        RhymeScan {
            scheme: scheme.to_string(),
            status: "ok".into(),
            hint: "Each rhyme letter appears once so far.".into(),
        }
    } else if misses == 0 {
        RhymeScan {
            scheme: scheme.to_string(),
            status: "ok".into(),
            hint: "The line endings follow the rhyme scheme.".into(),
        }
    } else if misses * 2 <= checked {
        RhymeScan {
            scheme: scheme.to_string(),
            status: "close".into(),
            hint: "Some line endings miss the rhyme scheme.".into(),
        }
    } else {
        RhymeScan {
            scheme: scheme.to_string(),
            status: "off".into(),
            hint: "The line endings do not follow the rhyme scheme.".into(),
        }
    }
}

fn detect_form(lines: &[LineScan]) -> String {
    if lines.len() >= 4 {
        let counts: Vec<u8> = lines.iter().take(4).map(|l| l.syllables).collect();
        if counts == [8, 6, 8, 6] {
            return "common_meter".into();
        }
        if counts.iter().all(|&n| n == 8) {
            return "quatrain".into();
        }
    }
    "free_verse".into()
}

/// Analyze lines against a form. This is the only syllable authority.
pub fn analyze_meter(input: &AnalyzeInput) -> MeterReport {
    let form = input.form.clone().unwrap_or_else(|| "common_meter".into());
    let pattern = input
        .target_pattern
        .clone()
        .or_else(|| form_pattern(&form))
        .unwrap_or_default();
    let rhyme_scheme = input
        .target_rhyme
        .clone()
        .unwrap_or_else(|| default_rhyme(&form).to_string());

    let lines = normalize_lines(&input.lines);
    let deadline = Instant::now() + SCAN_BUDGET;
    let mut raw = Vec::new();
    for line in &lines {
        if Instant::now() > deadline {
            break;
        }
        let (words, beats, oov) = scan_line(line);
        raw.push((line.clone(), words, beats, oov));
    }
    let counts: Vec<u8> = raw
        .iter()
        .map(|(_, _, beats, _)| beats.len() as u8)
        .collect();
    let offset = pattern_offset(&counts, &pattern);
    let mut scans = Vec::new();
    for (i, (line, words, beats, oov)) in raw.into_iter().enumerate() {
        let target = target_for_line(&pattern, i, offset);
        let (status, hint) = line_status(&beats, target);
        scans.push(LineScan {
            text: line,
            syllables: beats.len() as u8,
            beats,
            status,
            hint,
            oov_words: oov,
            words,
        });
    }
    let detected = detect_form(&scans);
    let rhyme = rhyme_report(&lines, &rhyme_scheme);
    let off = scans.iter().filter(|l| l.status == "off").count();
    let close = scans.iter().filter(|l| l.status == "close").count();
    let (overall, hint) = if scans.is_empty() {
        ("ok".into(), "Nothing to scan yet.".into())
    } else if off > 0 {
        (
            "off".into(),
            "Some lines sit off the pattern. The strip marks them.".into(),
        )
    } else if rhyme.status == "off" {
        (
            "close".into(),
            "The lines hold the beat. Some endings miss the rhyme.".into(),
        )
    } else if close > 0 || rhyme.status == "close" {
        (
            "close".into(),
            "Most lines hold. A few need a small nudge.".into(),
        )
    } else {
        ("ok".into(), "The lines sit on the beat.".into())
    };
    MeterReport {
        detected_form: detected,
        lines: scans,
        rhyme,
        overall,
        hint,
    }
}

/// Plain report for the model and the chat: beat marks and hints, no counts.
pub fn format_report(report: &MeterReport) -> String {
    let mut out = String::new();
    out.push_str(&report.hint);
    out.push('\n');
    for line in &report.lines {
        out.push('\n');
        out.push_str(&line.text);
        out.push('\n');
        for (i, stressed) in line.beats.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push(if *stressed { '●' } else { '·' });
        }
        out.push('\n');
        out.push_str(&line.hint);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&report.rhyme.hint);
    out
}

/// Convenience: scan a poem's text, one line per newline.
pub fn analyze_text(text: &str, form: &str) -> MeterReport {
    analyze_meter(&AnalyzeInput {
        lines: vec![text.to_string()],
        target_pattern: None,
        target_rhyme: None,
        form: Some(form.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beats_of(word: &str) -> (u8, bool) {
        let s = scan_word(word);
        (s.syllables, s.oov)
    }

    #[test]
    fn dictionary_loads_and_scans_common_words() {
        assert!(dict().words.len() > 100_000);
        assert_eq!(beats_of("amazing"), (3, false));
        assert_eq!(beats_of("grace"), (1, false));
        assert_eq!(beats_of("fire"), (1, false)); // hymn meter shortens fire to one beat
        assert_eq!(beats_of("michael"), (2, false));
        assert_eq!(beats_of("poetry"), (3, false));
        let amazing = scan_word("amazing");
        assert_eq!(amazing.stress, vec![false, true, false]);
    }

    #[test]
    fn oov_fallback_counts_names_without_the_dictionary() {
        let scan = scan_word("zorblaxia");
        assert!(scan.oov);
        assert!(scan.syllables >= 3);
        let silent = scan_word("lorvale");
        assert!(silent.oov);
        assert!(silent.syllables >= 2);
    }

    #[test]
    fn amazing_grace_first_line_is_common_meter() {
        let report = analyze_text(
            "Amazing grace how sweet the sound\nThat saved a wretch like me",
            "common_meter",
        );
        assert_eq!(report.lines[0].syllables, 8);
        assert_eq!(report.lines[1].syllables, 6);
        assert_eq!(report.lines[0].status, "ok");
        assert_eq!(report.lines[1].status, "ok");
        let shown = format_report(&report);
        assert!(shown.contains('●'));
        assert!(!shown.chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn extra_beat_is_close_with_plain_hint() {
        let report = analyze_meter(&AnalyzeInput {
            lines: vec!["Amazing grace how sweet the sound today".into()],
            target_pattern: Some(vec![8]),
            target_rhyme: None,
            form: Some("common_meter".into()),
        });
        assert_ne!(report.lines[0].status, "ok");
        assert!(!report.lines[0].hint.chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn rhyme_abcb_on_amazing_grace() {
        let report = analyze_text(
            "Amazing grace how sweet the sound\nThat saved a wretch like me\nI once was lost but now am found\nWas blind but now I see",
            "common_meter",
        );
        assert_eq!(report.rhyme.status, "ok");
    }

    /// Public-domain common-meter lines with the syllable count a human
    /// scanner would mark. The UI never shows these numbers; the test does.
    const COMMON_METER: &[(&str, u8)] = &[
        ("Amazing grace how sweet the sound", 8),
        ("That saved a wretch like me", 6),
        ("I once was lost but now am found", 8),
        ("Was blind but now I see", 6),
        ("Twas grace that taught my heart to fear", 8),
        ("And grace my fears relieved", 6),
        ("How precious did that grace appear", 8),
        ("The hour I first believed", 6),
        ("Through many dangers toils and snares", 8),
        ("I have already come", 6),
        ("Tis grace hath brought me safe thus far", 8),
        ("And grace will lead me home", 6),
        ("The Lord has promised good to me", 8),
        ("His word my hope secures", 6),
        ("He will my shield and portion be", 8),
        ("As long as life endures", 6),
        ("Yea when this flesh and heart shall fail", 8),
        ("And mortal life shall cease", 6),
        ("I shall possess within the veil", 8),
        ("A life of joy and peace", 6),
        ("When weve been there ten thousand years", 8),
        ("Bright shining as the sun", 6),
        ("Weve no less days to sing Gods praise", 8),
        ("Than when wed first begun", 6),
        ("Because I could not stop for Death", 8),
        ("He kindly stopped for me", 6),
        ("The carriage held but just us two", 8),
        ("And Immortality", 6),
        ("We slowly drove He knew no haste", 8),
        ("And I had put away", 6),
        ("My labor and my leisure too", 8),
        ("For His Civility", 6),
        ("We passed the School where Children strove", 8),
        ("At Recess in the Ring", 6),
        ("We passed the Fields of Gazing Grain", 8),
        ("We passed the Setting Sun", 6),
        ("Or rather He passed Us", 6),
        ("The Dews drew quivering and chill", 8),
        ("For only Gossamer my Gown", 8),
        ("My Tippet only Tulle", 6),
        ("We paused before a House that seemed", 8),
        ("A Swelling of the Ground", 6),
        ("The Roof was scarcely visible", 8),
        ("The Cornice in the Ground", 6),
        ("Since then tis Centuries and yet", 8),
        ("Feels shorter than the Day", 6),
        ("I first surmised the Horses Heads", 8),
        ("Were toward Eternity", 6),
        ("There is a garden in her face", 8),
        ("Where roses and white lilies grow", 8),
        ("A paradise is in that place", 8),
        ("Wherein all pleasant fruits do flow", 8),
        ("There cherries grow which none may buy", 8),
        ("Till cherry ripe themselves do cry", 8),
        ("My love is like a red red rose", 8),
        ("Thats newly sprung in June", 6),
        ("My love is like the melodie", 8),
        ("Thats sweetly played in tune", 6),
        ("As fair art thou my bonnie lass", 8),
        ("So deep in love am I", 6),
        ("And I will love thee still my dear", 8),
        ("Till a the seas gang dry", 6),
        ("Till a the seas gang dry my dear", 8),
        ("And the rocks melt with the sun", 6),
        ("And I will love thee still my dear", 8),
        ("While sands of life shall run", 6),
        ("And fare thee weel my only love", 8),
        ("And fare thee weel awhile", 6),
        ("And I will come again my love", 8),
        ("Though it were ten thousand mile", 6),
        ("The king sits in Dumferling toune", 8),
        ("Drinking the blude reid wine", 6),
        ("O whar will I get guid sailor", 8),
        ("To sail this ship of mine", 6),
        ("The first line that Sir Patrick read", 8),
        ("A loud laugh then laughed he", 6),
        ("The next line that Sir Patrick read", 8),
        ("The tear blinded his ee", 6),
        ("O wha will shoe my bonny foot", 8),
        ("And wha will glove my hand", 6),
        ("And wha will lace my middle jimp", 8),
        ("Wi a lang linen band", 6),
        ("O wha will kame my yellow hair", 8),
        ("Wi a new siller kame", 6),
        ("And wha will be my bairn's father", 8),
        ("Till Love Gregor come hame", 6),
        ("When all thy mercies O my God", 8),
        ("My rising soul surveys", 6),
        ("They hadna sailed a league a league", 8),
        ("A league but barely three", 6),
        ("O for a thousand tongues to sing", 8),
        ("And gurly grew the sea", 6),
        ("My great Redeemer's praise", 6),
        ("The glories of my God and King", 8),
        ("The triumphs of his grace", 6),
        ("Make my bed soon", 4),
        ("The king sits in Dumfermline town", 8),
        ("Drinking the blood red wine", 6),
        ("Jesus the name that charms our fears", 8),
        ("To sail this ship of mine", 6),
        ("O I will sail the seas for you", 8),
        ("That bids our sorrows cease", 6),
        ("A story of a sailor bold", 8),
    ];

    #[test]
    fn common_meter_benchmark_agrees_on_syllable_counts() {
        let mut agree = 0usize;
        let mut total = 0usize;
        let mut misses = Vec::new();
        for (line, expect) in COMMON_METER {
            total += 1;
            let (_, beats, _) = scan_line(line);
            let got = beats.len() as u8;
            if got == *expect {
                agree += 1;
            } else {
                misses.push(format!("{line:?} expected {expect} got {got}"));
            }
        }
        assert!(
            total >= 100,
            "benchmark needs at least 100 lines, got {total}"
        );
        let rate = agree as f64 / total as f64;
        assert!(
            rate >= 0.95,
            "common-meter agreement {agree}/{total} ({:.1}%), misses:\n{}",
            rate * 100.0,
            misses.join("\n")
        );
    }

    #[test]
    fn common_meter_accepts_a_clean_eight_six_pair() {
        let report = analyze_text(
            "The morning light across the bay\nStill holds the turning tide",
            "common_meter",
        );
        assert_eq!(report.lines[0].syllables, 8);
        assert_eq!(report.lines[1].syllables, 6);
        assert_eq!(report.lines[0].status, "ok");
        assert_eq!(report.lines[1].status, "ok");
        assert_eq!(report.overall, "ok");
    }

    #[test]
    fn common_meter_maps_a_short_line_scanned_on_its_own() {
        let report = analyze_meter(&AnalyzeInput {
            lines: vec!["Still holds the turning tide".into()],
            target_pattern: None,
            target_rhyme: None,
            form: Some("common_meter".into()),
        });
        assert_eq!(report.lines[0].syllables, 6);
        assert_eq!(report.lines[0].status, "ok");
        assert_ne!(report.overall, "off");
    }

    #[test]
    fn common_meter_realigns_a_pair_that_starts_on_the_short_line() {
        let report = analyze_text(
            "Still holds the turning tide\nThe morning light across the bay",
            "common_meter",
        );
        assert_eq!(report.lines[0].status, "ok");
        assert_eq!(report.lines[1].status, "ok");
        assert_eq!(report.overall, "ok");
    }

    #[test]
    fn stanza_sent_as_one_string_still_scans_each_line() {
        let report = analyze_meter(&AnalyzeInput {
            lines: vec![
                "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside"
                    .into(),
            ],
            target_pattern: None,
            target_rhyme: None,
            form: Some("common_meter".into()),
        });
        assert_eq!(report.lines.len(), 4);
        assert!(report.lines.iter().all(|l| l.status == "ok"), "{report:?}");
    }

    #[test]
    fn feminine_ending_and_initial_trochee_are_close_not_off() {
        let feminine = analyze_meter(&AnalyzeInput {
            lines: vec!["The morning light across the bay now".into()],
            target_pattern: Some(vec![8]),
            target_rhyme: None,
            form: Some("common_meter".into()),
        });
        assert_eq!(feminine.lines[0].status, "close");
        assert_ne!(feminine.lines[0].status, "off");

        // "Morning light across the bay still holds" — first foot turned, then iambic.
        let trochee = analyze_text("Morning light across the bay", "quatrain");
        assert_eq!(trochee.lines[0].syllables, 7);
        let turned = analyze_meter(&AnalyzeInput {
            lines: vec!["Garden light across the bay".into()],
            target_pattern: Some(vec![7]),
            target_rhyme: None,
            form: Some("quatrain".into()),
        });
        assert_ne!(turned.lines[0].status, "off");
        assert!(
            turned.lines[0].status == "ok" || turned.lines[0].status == "close",
            "{}",
            turned.lines[0].status
        );
    }

    #[test]
    fn quatrain_and_ballad_and_free_verse_keep_their_own_checks() {
        let quatrain = analyze_text(
            "The morning light across the bay\nI kept the words I could not say\nThe quiet harbor holds the tide\nAnd evening walks the other side",
            "quatrain",
        );
        assert!(
            quatrain.lines.iter().all(|l| l.status != "off"),
            "{:?}",
            quatrain
                .lines
                .iter()
                .map(|l| (&l.text, l.syllables, &l.status))
                .collect::<Vec<_>>()
        );

        let ballad = analyze_text(
            "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside",
            "ballad",
        );
        assert!(ballad.lines.iter().all(|l| l.status == "ok"));

        let free = analyze_text(
            "A short line\nAnd a longer wandering line of talk",
            "free_verse",
        );
        assert!(free.lines.iter().all(|l| l.status == "ok"));
        assert_eq!(free.overall, "ok");
    }

    #[test]
    fn rhyme_miss_does_not_say_the_lines_left_the_pattern() {
        let report = analyze_text(
            "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd named the empty chair",
            "common_meter",
        );
        assert!(report.lines.iter().all(|l| l.status == "ok"));
        assert_eq!(report.rhyme.status, "off");
        assert_ne!(report.overall, "off");
        assert!(!report.hint.contains("off the pattern"));
    }
}
