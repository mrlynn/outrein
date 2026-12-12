//! Energy and hosted-price estimates.
//!
//! Duration comes from Ollama's timing fields when a run recorded them.
//! Watt-hours multiply that duration by a wattage. The wattage is a
//! powermetrics sample when that tool can run without administrator rights,
//! otherwise a per-chip default or a number from Settings. Hosted prices
//! come from a local JSON table. Nothing here contacts a network.

use std::sync::OnceLock;
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppResult;

pub const SETTING_POWER_WATTS: &str = "power_watts";
pub const SETTING_USD_PER_KWH: &str = "usd_per_kwh";
pub const SETTING_PRICE_TABLE: &str = "price_table";
pub const SETTING_POWER_AUTO_WATTS: &str = "power_auto_watts";
pub const SETTING_POWER_AUTO_SOURCE: &str = "power_auto_source";
pub const SETTING_POWER_AUTO_DETAIL: &str = "power_auto_detail";
pub const SETTING_POWER_AUTO_AT: &str = "power_auto_at";
pub const SETTING_POWER_CHIP: &str = "power_chip";

const DEFAULT_USD_PER_KWH: f64 = 0.16;
const MAX_WATTS: f64 = 2_000.0;
const MAX_USD_PER_KWH: f64 = 100.0;
const MAX_USD_PER_MILLION: f64 = 10_000.0;
const SAMPLE_FRESH: Duration = Duration::from_secs(24 * 60 * 60);

const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "exec",
    "shell",
    "script",
    "entrypoint",
    "argv",
    "bin",
];

/// One slice of model work. Prefer `total_ns` (Ollama's total_duration).
/// Otherwise the parts that were reported. `wall_ms` is the harness clock.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimingSample {
    pub load_ns: Option<u64>,
    pub prompt_eval_ns: Option<u64>,
    pub eval_ns: Option<u64>,
    pub total_ns: Option<u64>,
    pub wall_ms: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub passed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Total,
    Parts,
    Wall,
    Mixed,
    None,
}

impl Basis {
    pub fn as_str(self) -> &'static str {
        match self {
            Basis::Total => "total",
            Basis::Parts => "parts",
            Basis::Wall => "wall",
            Basis::Mixed => "mixed",
            Basis::None => "none",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudQuote {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub usd: f64,
    pub source_url: String,
    pub as_of: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CostEstimate {
    pub summary: String,
    pub energy_wh: Option<f64>,
    pub electricity_usd: Option<f64>,
    pub cloud: Vec<CloudQuote>,
    pub wh_per_passed: Option<f64>,
    pub watts: f64,
    /// `measured` or `estimated`.
    pub power_source: String,
    /// `total`, `parts`, `wall`, `mixed`, or `none`.
    pub duration_basis: String,
    pub duration_ns: Option<u64>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub passed: u64,
    /// False when any sample lacked a duration, so a per-pass figure would be low.
    pub complete: bool,
    pub usd_per_kwh: f64,
    pub price_as_of: String,
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PowerChoice {
    pub watts: f64,
    pub source: String,
    pub detail: String,
    pub chip: String,
}

#[derive(Debug, Clone)]
pub struct CostContext {
    pub power: PowerChoice,
    pub usd_per_kwh: f64,
    pub prices: PriceTable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChipFile {
    as_of: String,
    note: String,
    fallback_watts: f64,
    fallback_note: String,
    chips: Vec<ChipRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChipRow {
    #[serde(rename = "match")]
    key: String,
    watts: f64,
    note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceTable {
    pub as_of: String,
    pub note: String,
    pub models: Vec<PriceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PriceEntry {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub input_per_million_usd: f64,
    pub output_per_million_usd: f64,
    pub source_url: String,
    pub as_of: String,
}

fn chips() -> &'static ChipFile {
    static FILE: OnceLock<ChipFile> = OnceLock::new();
    FILE.get_or_init(|| {
        parse_chips(include_str!("../cost/chips.json")).expect("built-in chip table")
    })
}

pub fn bundled_prices() -> &'static PriceTable {
    static FILE: OnceLock<PriceTable> = OnceLock::new();
    FILE.get_or_init(|| {
        parse_prices(include_str!("../cost/prices.json")).expect("built-in price table")
    })
}

fn parse_chips(text: &str) -> Result<ChipFile, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("chip table: {err}"))?;
    refuse_executable(&value, "chip table")?;
    let file: ChipFile =
        serde_json::from_value(value).map_err(|err| format!("chip table: {err}"))?;
    if !file.fallback_watts.is_finite() || !(0.0..=MAX_WATTS).contains(&file.fallback_watts) {
        return Err("the fallback wattage is not usable".into());
    }
    check_date("chip table asOf", &file.as_of)?;
    for row in &file.chips {
        if row.key.trim().is_empty() {
            return Err("a chip row needs a match string".into());
        }
        if !row.watts.is_finite() || !(0.0..=MAX_WATTS).contains(&row.watts) {
            return Err(format!(
                "chip `{}` has a wattage that is not usable",
                row.key
            ));
        }
    }
    Ok(file)
}

pub fn parse_prices(text: &str) -> Result<PriceTable, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("price table: {err}"))?;
    refuse_executable(&value, "price table")?;
    let table: PriceTable =
        serde_json::from_value(value).map_err(|err| format!("price table: {err}"))?;
    validate_prices(&table)?;
    Ok(table)
}

pub fn validate_prices(table: &PriceTable) -> Result<(), String> {
    check_date("price table asOf", &table.as_of)?;
    if table.note.trim().is_empty() {
        return Err("the price table needs a note about what the numbers are".into());
    }
    if table.models.is_empty() {
        return Err("the price table needs at least one model".into());
    }
    let mut seen = Vec::new();
    for entry in &table.models {
        if entry.id.trim().is_empty()
            || entry.id.len() > 80
            || !entry
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(format!("price id `{}` should be a short token", entry.id));
        }
        if seen.iter().any(|id| id == &entry.id) {
            return Err(format!("price id `{}` is listed twice", entry.id));
        }
        seen.push(entry.id.clone());
        if entry.name.trim().is_empty() || entry.provider.trim().is_empty() {
            return Err(format!("`{}` needs a name and a provider", entry.id));
        }
        for (label, price) in [
            ("input", entry.input_per_million_usd),
            ("output", entry.output_per_million_usd),
        ] {
            if !price.is_finite() || !(0.0..=MAX_USD_PER_MILLION).contains(&price) {
                return Err(format!(
                    "`{}` has an {label} price that is not a usable dollar amount",
                    entry.id
                ));
            }
        }
        if !entry.source_url.starts_with("https://") {
            return Err(format!(
                "`{}` needs an https source URL. Prices are not fetched.",
                entry.id
            ));
        }
        check_date(&format!("`{}` asOf", entry.id), &entry.as_of)?;
    }
    Ok(())
}

fn check_date(field: &str, value: &str) -> Result<(), String> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(format!("{field} should be a date like 2025-12-02"));
    }
    let year: u32 = value[0..4]
        .parse()
        .map_err(|_| format!("{field} should be a date"))?;
    let month: u32 = value[5..7]
        .parse()
        .map_err(|_| format!("{field} should be a date"))?;
    let day: u32 = value[8..10]
        .parse()
        .map_err(|_| format!("{field} should be a date"))?;
    if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(format!("{field} should be a real calendar date"));
    }
    Ok(())
}

fn refuse_executable(value: &serde_json::Value, path: &str) -> Result<(), String> {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                if FORBIDDEN_KEYS
                    .iter()
                    .any(|bad| key.eq_ignore_ascii_case(bad))
                {
                    return Err(format!(
                        "refusing executable content `{key}` in {path}. This file cannot carry a command."
                    ));
                }
                refuse_executable(child, &format!("{path}.{key}"))?;
            }
            Ok(())
        }
        serde_json::Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                refuse_executable(child, &format!("{path}[{index}]"))?;
            }
            Ok(())
        }
        serde_json::Value::String(text) if text.starts_with("#!") => Err(format!(
            "refusing executable content in {path}. This file cannot contain a script."
        )),
        _ => Ok(()),
    }
}

/// Longest matching chip wins, so "Apple M3 Pro" does not use the base M3 row.
pub fn chip_default(chip: &str) -> (f64, String) {
    let file = chips();
    let hay = chip.to_ascii_lowercase();
    let mut best: Option<&ChipRow> = None;
    for row in &file.chips {
        if hay.contains(&row.key.to_ascii_lowercase()) {
            let longer = best
                .map(|current| row.key.len() > current.key.len())
                .unwrap_or(true);
            if longer {
                best = Some(row);
            }
        }
    }
    match best {
        Some(row) => (
            row.watts,
            format!(
                "Estimated {} W for {}, from the built-in chip table ({}). {}. Not a measurement of this machine.",
                format_watts(row.watts),
                chip,
                file.as_of,
                row.note
            ),
        ),
        None => (
            file.fallback_watts,
            format!(
                "Estimated {} W. {}. Not a measurement of this machine.",
                format_watts(file.fallback_watts),
                file.fallback_note
            ),
        ),
    }
}

pub fn parse_user_watts(text: &str) -> Result<Option<f64>, String> {
    parse_unit(
        text,
        0.0,
        MAX_WATTS,
        "Power should be a number of watts, or blank to use the automatic estimate.",
        "Power should be between 0 and 2000 watts.",
    )
}

pub fn parse_usd_per_kwh(text: &str) -> Result<Option<f64>, String> {
    parse_unit(
        text,
        0.0,
        MAX_USD_PER_KWH,
        "Electricity price should be dollars per kWh, or blank for 0.16.",
        "Electricity price should be between 0 and 100 dollars per kWh.",
    )
}

fn parse_unit(
    text: &str,
    min: f64,
    max: f64,
    empty_ok: &str,
    range: &str,
) -> Result<Option<f64>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let value: f64 = text.parse().map_err(|_| empty_ok.to_string())?;
    if !value.is_finite() || value < min || value > max {
        return Err(range.into());
    }
    Ok(Some(value))
}

/// Blank user watts means automatic. A saved powermetrics sample wins over the chip table.
/// A number from Settings wins over both, and is still an estimate.
pub fn resolve_power(
    user_watts: Option<f64>,
    chip: &str,
    probe: Result<f64, String>,
) -> PowerChoice {
    if let Some(watts) =
        user_watts.filter(|watts| watts.is_finite() && (0.0..=MAX_WATTS).contains(watts))
    {
        return PowerChoice {
            watts,
            source: "estimated".into(),
            detail: format!(
                "Estimated {} W, the number set in Settings. Not a measurement of this run.",
                format_watts(watts)
            ),
            chip: chip.to_string(),
        };
    }
    match probe {
        Ok(watts) if watts.is_finite() && watts > 0.0 && watts <= MAX_WATTS => PowerChoice {
            watts,
            source: "measured".into(),
            detail: format!(
                "Power is {} W from powermetrics (combined CPU, GPU, and ANE), a short sample taken without administrator rights. It is a measurement of the machine at sample time, not a meter on this run.",
                format_watts(watts)
            ),
            chip: chip.to_string(),
        },
        other => {
            let (watts, mut detail) = chip_default(chip);
            let err = match other {
                Err(err) => err,
                Ok(_) => "powermetrics returned a wattage that is not usable, so the chip default is used.".into(),
            };
            if !err.is_empty() && !detail.contains(&err) {
                detail = format!("{detail} {err}");
            }
            PowerChoice {
                watts,
                source: "estimated".into(),
                detail,
                chip: chip.to_string(),
            }
        }
    }
}

/// Watt-hours = watts × hours. Hours come from nanoseconds.
/// `None` when the wattage is not a usable number.
pub fn energy_wh(duration_ns: u64, watts: f64) -> Option<f64> {
    if !watts.is_finite() || !(0.0..=MAX_WATTS).contains(&watts) {
        return None;
    }
    let hours = (duration_ns as f64) / 1e9 / 3_600.0;
    let wh = watts * hours;
    wh.is_finite().then_some(wh)
}

pub fn electricity_usd(wh: f64, usd_per_kwh: f64) -> Option<f64> {
    if !wh.is_finite()
        || wh < 0.0
        || !usd_per_kwh.is_finite()
        || !(0.0..=MAX_USD_PER_KWH).contains(&usd_per_kwh)
    {
        return None;
    }
    let usd = (wh / 1_000.0) * usd_per_kwh;
    usd.is_finite().then_some(usd)
}

pub fn cloud_usd(
    prompt_tokens: u64,
    completion_tokens: u64,
    input_per_million: f64,
    output_per_million: f64,
) -> Option<f64> {
    if !input_per_million.is_finite()
        || !(0.0..=MAX_USD_PER_MILLION).contains(&input_per_million)
        || !output_per_million.is_finite()
        || !(0.0..=MAX_USD_PER_MILLION).contains(&output_per_million)
    {
        return None;
    }
    let usd = (prompt_tokens as f64) / 1_000_000.0 * input_per_million
        + (completion_tokens as f64) / 1_000_000.0 * output_per_million;
    usd.is_finite().then_some(usd)
}

pub fn wh_per_passed(wh: f64, passed: u64) -> Option<f64> {
    if passed == 0 || !wh.is_finite() || wh < 0.0 {
        return None;
    }
    let value = wh / passed as f64;
    value.is_finite().then_some(value)
}

pub fn resolve_one(sample: &TimingSample) -> (Option<u64>, Basis) {
    if let Some(total) = sample.total_ns {
        return (Some(total), Basis::Total);
    }
    let mut sum = 0u64;
    let mut any = false;
    for ns in [sample.load_ns, sample.prompt_eval_ns, sample.eval_ns]
        .into_iter()
        .flatten()
    {
        sum = sum.saturating_add(ns);
        any = true;
    }
    if any {
        return (Some(sum), Basis::Parts);
    }
    if let Some(ms) = sample.wall_ms {
        return (Some(ms.saturating_mul(1_000_000)), Basis::Wall);
    }
    (None, Basis::None)
}

/// Sum of Ollama timings across steps. `None` when no step reported model time,
/// so the caller can fall back to the wall clock without double counting.
pub fn prefer_model_duration(samples: &[TimingSample]) -> Option<(u64, String)> {
    let mut total = 0u64;
    let mut any = false;
    let mut saw_total = false;
    let mut saw_parts = false;
    for sample in samples {
        let (ns, basis) = resolve_one(sample);
        if !matches!(basis, Basis::Total | Basis::Parts) {
            continue;
        }
        if let Some(ns) = ns {
            total = total.saturating_add(ns);
            any = true;
            match basis {
                Basis::Total => saw_total = true,
                Basis::Parts => saw_parts = true,
                _ => {}
            }
        }
    }
    if !any {
        return None;
    }
    let label = if saw_total && saw_parts {
        "mixed"
    } else if saw_total {
        "total"
    } else {
        "parts"
    };
    Some((total, label.into()))
}

pub fn stamp(conn: &Connection, samples: &[TimingSample]) -> CostEstimate {
    estimate(samples, &context_from_conn(conn))
}

pub fn estimate(samples: &[TimingSample], ctx: &CostContext) -> CostEstimate {
    let mut duration = 0u64;
    let mut any_duration = false;
    let mut missing_duration = false;
    let mut basis = Basis::None;
    let mut prompt_tokens: Option<u64> = None;
    let mut completion_tokens: Option<u64> = None;
    let mut tokens_incomplete = false;
    let mut passed = 0u64;
    let mut passed_missing_duration = false;

    for sample in samples {
        let (ns, sample_basis) = resolve_one(sample);
        match ns {
            Some(ns) => {
                duration = duration.saturating_add(ns);
                any_duration = true;
                basis = coarsen(basis, sample_basis);
            }
            None => {
                missing_duration = true;
                if sample.passed {
                    passed_missing_duration = true;
                }
            }
        }
        if sample.passed {
            passed += 1;
        }
        match sample.prompt_tokens {
            Some(count) => prompt_tokens = Some(prompt_tokens.unwrap_or(0).saturating_add(count)),
            None => tokens_incomplete = true,
        }
        match sample.completion_tokens {
            Some(count) => {
                completion_tokens = Some(completion_tokens.unwrap_or(0).saturating_add(count))
            }
            None => tokens_incomplete = true,
        }
    }
    if samples.is_empty() {
        missing_duration = true;
    }
    let duration_ns = any_duration.then_some(duration);
    let complete = any_duration && !missing_duration && !passed_missing_duration;
    let energy = duration_ns.and_then(|ns| energy_wh(ns, ctx.power.watts));
    let electricity = energy.and_then(|wh| electricity_usd(wh, ctx.usd_per_kwh));
    let have_tokens = prompt_tokens.is_some() || completion_tokens.is_some();
    let cloud = if have_tokens {
        let prompt = prompt_tokens.unwrap_or(0);
        let completion = completion_tokens.unwrap_or(0);
        ctx.prices
            .models
            .iter()
            .filter_map(|entry| {
                let usd = cloud_usd(
                    prompt,
                    completion,
                    entry.input_per_million_usd,
                    entry.output_per_million_usd,
                )?;
                Some(CloudQuote {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    provider: entry.provider.clone(),
                    usd,
                    source_url: entry.source_url.clone(),
                    as_of: entry.as_of.clone(),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let per_pass = if complete {
        energy.and_then(|wh| wh_per_passed(wh, passed))
    } else {
        None
    };

    let mut assumptions = vec![ctx.power.detail.clone()];
    assumptions.push(duration_assumption(basis, any_duration, missing_duration));
    assumptions.push(format!(
        "Electricity uses {} $/kWh from Settings. It is not a utility bill.",
        format_rate(ctx.usd_per_kwh)
    ));
    if let Some(usd) = electricity {
        assumptions.push(format!(
            "At that rate the electricity is about {}. It is still an estimate.",
            format_usd(usd)
        ));
    }
    if have_tokens {
        assumptions.push(format!(
            "Hosted prices are public list prices as of {}, in dollars per million tokens. They are not a quote. OpenHarness does not fetch them. {}",
            ctx.prices.as_of, ctx.prices.note
        ));
        if tokens_incomplete {
            assumptions.push(
                "Some steps did not report a token count. Those steps are left out of the hosted comparison, not filled in from the text.".into(),
            );
        }
    } else {
        assumptions.push(
            "No token counts were reported, so there is no hosted comparison. Counts are not guessed from the reply text.".into(),
        );
    }
    if passed_missing_duration {
        assumptions.push(
            "A passed run had no timing, so watt-hours per passed probe is left blank rather than understated.".into(),
        );
    } else if passed == 0 && any_duration {
        assumptions.push(
            "Nothing in this total was scored as a passed probe, so there is no watt-hour per pass.".into(),
        );
    }
    assumptions.push(
        "The figure is rounded for reading. It is the product of the recorded duration and the wattage above.".into(),
    );

    let summary = summary_line(duration_ns, energy, ctx.power.watts, &ctx.power.source);
    CostEstimate {
        summary,
        energy_wh: energy,
        electricity_usd: electricity,
        cloud,
        wh_per_passed: per_pass,
        watts: ctx.power.watts,
        power_source: ctx.power.source.clone(),
        duration_basis: basis.as_str().into(),
        duration_ns,
        prompt_tokens,
        completion_tokens,
        passed,
        complete,
        usd_per_kwh: ctx.usd_per_kwh,
        price_as_of: ctx.prices.as_of.clone(),
        assumptions,
    }
}

fn coarsen(current: Basis, next: Basis) -> Basis {
    if current == Basis::None || current == next {
        return next;
    }
    Basis::Mixed
}

fn duration_assumption(basis: Basis, any: bool, missing: bool) -> String {
    if !any {
        return "No timing was recorded, so energy is left blank.".into();
    }
    let sentence = match basis {
        Basis::Total => {
            "Duration is Ollama's total_duration, which covers load, prompt evaluation, and generation. The harness around that request is not included."
        }
        Basis::Parts => {
            "Duration sums the Ollama timing fields that were reported. Fields the server omitted are not guessed."
        }
        Basis::Wall => {
            "Duration is wall-clock time, which includes the harness, not only the model."
        }
        Basis::Mixed => {
            "Duration mixes Ollama timings and wall-clock time. Wall-clock includes the harness."
        }
        Basis::None => "No timing was recorded, so energy is left blank.",
    };
    if missing {
        format!("{sentence} Steps with no timing are left out of the total.")
    } else {
        sentence.into()
    }
}

fn summary_line(duration_ns: Option<u64>, energy: Option<f64>, watts: f64, source: &str) -> String {
    let label = if source == "measured" {
        "measured"
    } else {
        "estimate"
    };
    match (duration_ns, energy) {
        (Some(ns), Some(wh)) => format!(
            "{} · roughly {} at {} W · {label}",
            format_duration(ns),
            format_wh(wh),
            format_watts(watts)
        ),
        _ => format!("No timing recorded · {label}"),
    }
}

pub fn format_duration(ns: u64) -> String {
    let seconds = ns as f64 / 1e9;
    if seconds < 1.0 {
        return "Under a second".into();
    }
    if seconds < 90.0 {
        let rounded = seconds.round() as u64;
        if rounded == 1 {
            return "About 1 second".into();
        }
        return format!("About {rounded} seconds");
    }
    let minutes = seconds / 60.0;
    if minutes < 90.0 {
        if (minutes - minutes.round()).abs() < 0.08 {
            let rounded = minutes.round() as u64;
            if rounded == 1 {
                return "About 1 minute".into();
            }
            return format!("About {rounded} minutes");
        }
        return format!("About {:.1} minutes", minutes);
    }
    format!("About {:.1} hours", minutes / 60.0)
}

pub fn format_wh(wh: f64) -> String {
    if !wh.is_finite() || wh < 0.0 {
        return "unknown".into();
    }
    if wh == 0.0 {
        return "0 Wh".into();
    }
    if wh < 0.01 {
        return "under 0.01 Wh".into();
    }
    format!("{} Wh", format_number(wh, if wh < 10.0 { 2 } else { 1 }))
}

pub fn format_wh_label(wh: Option<f64>) -> String {
    match wh {
        Some(value) => format!("~{}", format_wh(value).trim_end_matches(" Wh")),
        None => "unknown".into(),
    }
}

fn format_number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.into()
    }
}

pub fn format_watts(watts: f64) -> String {
    format_number(
        watts,
        if (watts - watts.round()).abs() < 1e-6 {
            0
        } else {
            1
        },
    )
}

fn format_rate(rate: f64) -> String {
    format_number(rate, 2)
}

pub fn format_usd(usd: f64) -> String {
    if !usd.is_finite() || usd < 0.0 {
        return "unknown".into();
    }
    if usd < 0.000_000_5 {
        return "$0".into();
    }
    if usd < 0.01 {
        return format!("${usd:.4}");
    }
    format!("${usd:.2}")
}

pub fn detect_chip() -> String {
    brand_from_os()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(target_os = "macos")]
fn brand_from_os() -> Option<String> {
    let output = std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(target_os = "linux")]
fn brand_from_os() -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("model name") else {
            continue;
        };
        let name = rest.split(':').nth(1).unwrap_or("").trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn brand_from_os() -> Option<String> {
    None
}

struct PowerCapture {
    text: String,
    ok: bool,
}

/// Runs powermetrics only when it does not need administrator rights.
/// A failure, including a permissions error, is the fallback path.
pub fn sample_system_power() -> Result<f64, String> {
    let captured = capture_powermetrics()?;
    interpret_powermetrics(&captured.text, captured.ok)
}

fn capture_powermetrics() -> Result<PowerCapture, String> {
    #[cfg(target_os = "macos")]
    {
        capture_powermetrics_macos()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("powermetrics is only available on macOS, so the chip default is used.".into())
    }
}

#[cfg(target_os = "macos")]
fn capture_powermetrics_macos() -> Result<PowerCapture, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut child = Command::new("powermetrics")
        .args(["-n", "1", "-i", "200", "--samplers", "cpu_power"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            format!("could not run powermetrics ({err}), so the chip default is used.")
        })?;
    let started = Instant::now();
    loop {
        if started.elapsed() > Duration::from_secs(2) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("powermetrics did not finish quickly, so the chip default is used.".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut text = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut text);
                }
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut text);
                }
                return Ok(PowerCapture {
                    text,
                    ok: status.success(),
                });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(err) => {
                return Err(format!(
                    "powermetrics stopped ({err}), so the chip default is used."
                ));
            }
        }
    }
}

pub fn interpret_powermetrics(text: &str, exit_ok: bool) -> Result<f64, String> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("superuser")
        || lower.contains("administrator")
        || lower.contains("operation not permitted")
        || lower.contains("permission denied")
    {
        return Err("powermetrics needs administrator rights, so it was not used.".into());
    }
    if let Some(watts) = labeled_power(text, "Combined Power") {
        return Ok(watts);
    }
    let mut sum = 0.0;
    let mut any = false;
    for label in ["CPU Power", "GPU Power", "ANE Power"] {
        if let Some(watts) = labeled_power(text, label) {
            sum += watts;
            any = true;
        }
    }
    if any && sum.is_finite() && sum > 0.0 && sum <= MAX_WATTS {
        return Ok(sum);
    }
    if !exit_ok {
        return Err(
            "powermetrics did not return a power sample, so the chip default is used.".into(),
        );
    }
    Err("powermetrics output had no combined power line, so the chip default is used.".into())
}

fn labeled_power(text: &str, label: &str) -> Option<f64> {
    for line in text.lines() {
        if !line
            .to_ascii_lowercase()
            .contains(&label.to_ascii_lowercase())
        {
            continue;
        }
        if let Some(watts) = last_power_value(line) {
            return Some(watts);
        }
    }
    None
}

fn last_power_value(line: &str) -> Option<f64> {
    let lower = line.to_ascii_lowercase();
    let mw = lower.contains("mw");
    let mut number = String::new();
    let mut last: Option<f64> = None;
    for ch in line.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            number.push(ch);
        } else if !number.is_empty() {
            if let Ok(value) = number.parse::<f64>() {
                last = Some(value);
            }
            number.clear();
        }
    }
    if !number.is_empty()
        && let Ok(value) = number.parse::<f64>()
    {
        last = Some(value);
    }
    let value = last.filter(|value| value.is_finite() && *value >= 0.0)?;
    let watts = if mw { value / 1_000.0 } else { value };
    (watts.is_finite() && watts <= MAX_WATTS).then_some(watts)
}

pub fn context_from_conn(conn: &Connection) -> CostContext {
    let user = db::get_setting(conn, SETTING_POWER_WATTS)
        .ok()
        .flatten()
        .as_deref()
        .and_then(|text| parse_user_watts(text).ok())
        .flatten();
    let rate = db::get_setting(conn, SETTING_USD_PER_KWH)
        .ok()
        .flatten()
        .as_deref()
        .and_then(|text| parse_usd_per_kwh(text).ok())
        .flatten()
        .unwrap_or(DEFAULT_USD_PER_KWH);
    let chip = db::get_setting(conn, SETTING_POWER_CHIP)
        .ok()
        .flatten()
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(detect_chip);
    let probe = saved_probe(conn);
    let prices = db::get_setting(conn, SETTING_PRICE_TABLE)
        .ok()
        .flatten()
        .filter(|text| !text.trim().is_empty())
        .and_then(|text| parse_prices(&text).ok())
        .unwrap_or_else(|| bundled_prices().clone());
    CostContext {
        power: resolve_power(user, &chip, probe),
        usd_per_kwh: rate,
        prices,
    }
}

fn saved_probe(conn: &Connection) -> Result<f64, String> {
    let source = db::get_setting(conn, SETTING_POWER_AUTO_SOURCE)
        .ok()
        .flatten()
        .unwrap_or_default();
    if source != "measured" {
        let detail = db::get_setting(conn, SETTING_POWER_AUTO_DETAIL)
            .ok()
            .flatten()
            .unwrap_or_else(|| "Power has not been sampled on this machine.".into());
        return Err(detail);
    }
    if !sample_is_fresh(conn) {
        return Err(
            "The powermetrics sample is more than a day old, so the chip default is used.".into(),
        );
    }
    let watts = db::get_setting(conn, SETTING_POWER_AUTO_WATTS)
        .ok()
        .flatten()
        .and_then(|text| text.parse::<f64>().ok());
    match watts {
        Some(watts) if watts.is_finite() && watts > 0.0 && watts <= MAX_WATTS => Ok(watts),
        _ => Err(
            "The saved powermetrics sample could not be read, so the chip default is used.".into(),
        ),
    }
}

fn sample_is_fresh(conn: &Connection) -> bool {
    let Some(text) = db::get_setting(conn, SETTING_POWER_AUTO_AT).ok().flatten() else {
        return false;
    };
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(&text) else {
        return false;
    };
    let age = chrono::Utc::now().signed_duration_since(at.with_timezone(&chrono::Utc));
    age.num_seconds() >= 0 && age.to_std().map(|age| age <= SAMPLE_FRESH).unwrap_or(false)
}

pub fn record_probe(conn: &Connection, probe: Result<f64, String>) -> AppResult<()> {
    let chip = detect_chip();
    db::set_setting(conn, SETTING_POWER_CHIP, &chip)?;
    let now = chrono::Utc::now().to_rfc3339();
    db::set_setting(conn, SETTING_POWER_AUTO_AT, &now)?;
    match probe {
        Ok(watts) if watts.is_finite() && watts > 0.0 && watts <= MAX_WATTS => {
            db::set_setting(conn, SETTING_POWER_AUTO_SOURCE, "measured")?;
            db::set_setting(conn, SETTING_POWER_AUTO_WATTS, &format_watts(watts))?;
            db::set_setting(
                conn,
                SETTING_POWER_AUTO_DETAIL,
                "powermetrics returned a combined power sample without administrator rights.",
            )?;
        }
        Ok(_) => {
            db::set_setting(conn, SETTING_POWER_AUTO_SOURCE, "estimated")?;
            db::set_setting(conn, SETTING_POWER_AUTO_WATTS, "")?;
            db::set_setting(
                conn,
                SETTING_POWER_AUTO_DETAIL,
                "powermetrics returned a wattage that is not usable, so the chip default is used.",
            )?;
        }
        Err(err) => {
            db::set_setting(conn, SETTING_POWER_AUTO_SOURCE, "estimated")?;
            db::set_setting(conn, SETTING_POWER_AUTO_WATTS, "")?;
            db::set_setting(conn, SETTING_POWER_AUTO_DETAIL, &err)?;
        }
    }
    Ok(())
}

pub fn refresh_power(conn: &Connection) -> AppResult<PowerChoice> {
    let probe = sample_system_power();
    record_probe(conn, probe)?;
    Ok(context_from_conn(conn).power)
}

pub fn set_cost_settings(
    conn: &Connection,
    watts: &str,
    usd_per_kwh: &str,
    prices_json: &str,
) -> Result<(), String> {
    let watts_value = parse_user_watts(watts)?;
    let rate = parse_usd_per_kwh(usd_per_kwh)?;
    let stored_prices = if prices_json.trim().is_empty() {
        String::new()
    } else {
        let table = parse_prices(prices_json)?;
        if table == *bundled_prices() {
            String::new()
        } else {
            serde_json::to_string(&table).map_err(|err| err.to_string())?
        }
    };
    let watts_text = watts_value.map(format_watts).unwrap_or_default();
    let rate_text = rate.map(format_rate).unwrap_or_default();
    db::set_setting(conn, SETTING_POWER_WATTS, &watts_text).map_err(|err| err.to_string())?;
    db::set_setting(conn, SETTING_USD_PER_KWH, &rate_text).map_err(|err| err.to_string())?;
    db::set_setting(conn, SETTING_PRICE_TABLE, &stored_prices).map_err(|err| err.to_string())?;
    Ok(())
}

pub fn price_table_is_custom(conn: &Connection) -> bool {
    db::get_setting(conn, SETTING_PRICE_TABLE)
        .ok()
        .flatten()
        .is_some_and(|text| !text.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(watts: f64) -> CostContext {
        CostContext {
            power: PowerChoice {
                watts,
                source: "estimated".into(),
                detail: format!(
                    "Estimated {watts} W for Apple M3 Pro, from the built-in chip table."
                ),
                chip: "Apple M3 Pro".into(),
            },
            usd_per_kwh: 0.16,
            prices: bundled_prices().clone(),
        }
    }

    fn total(ns: u64, prompt: u64, completion: u64, passed: bool) -> TimingSample {
        TimingSample {
            total_ns: Some(ns),
            prompt_tokens: Some(prompt),
            completion_tokens: Some(completion),
            passed,
            ..TimingSample::default()
        }
    }

    #[test]
    fn two_minutes_at_18_watts_is_about_0_6_wh() {
        let wh = energy_wh(120_000_000_000, 18.0).unwrap();
        assert!((wh - 0.6).abs() < 1e-9, "{wh}");
        let estimate = estimate(&[total(120_000_000_000, 1_000, 200, true)], &ctx(18.0));
        assert!((estimate.energy_wh.unwrap() - 0.6).abs() < 1e-9);
        assert!(
            estimate.summary.contains("2 minutes"),
            "{}",
            estimate.summary
        );
        assert!(estimate.summary.contains("0.6 Wh"), "{}", estimate.summary);
        assert!(estimate.summary.contains("18 W"), "{}", estimate.summary);
        assert!(
            estimate.summary.contains("estimate"),
            "{}",
            estimate.summary
        );
        assert_eq!(estimate.power_source, "estimated");
        assert_eq!(estimate.duration_basis, "total");
        assert!((estimate.wh_per_passed.unwrap() - 0.6).abs() < 1e-9);
        let bill = electricity_usd(0.6, 0.16).unwrap();
        assert!((bill - 0.000096).abs() < 1e-12, "{bill}");
    }

    #[test]
    fn energy_edges_refuse_unusable_wattage_and_a_zero_pass_count() {
        assert_eq!(energy_wh(0, 18.0), Some(0.0));
        assert_eq!(energy_wh(1_000_000_000, 0.0), Some(0.0));
        assert!(energy_wh(1_000_000_000, -1.0).is_none());
        assert!(energy_wh(1_000_000_000, f64::NAN).is_none());
        assert!(energy_wh(1_000_000_000, f64::INFINITY).is_none());
        assert!(energy_wh(1_000_000_000, 2_001.0).is_none());
        assert!(energy_wh(u64::MAX, 18.0).unwrap().is_finite());
        assert!(electricity_usd(1.0, -0.1).is_none());
        assert!(electricity_usd(f64::NAN, 0.16).is_none());
        assert!(wh_per_passed(1.0, 0).is_none());
        assert!((wh_per_passed(1.0, 2).unwrap() - 0.5).abs() < 1e-12);
        assert!(cloud_usd(1_000, 0, -1.0, 1.0).is_none());
        assert!(cloud_usd(1_000, 500, f64::NAN, 1.0).is_none());
        let empty = estimate(&[], &ctx(18.0));
        assert!(empty.energy_wh.is_none());
        assert!(empty.summary.contains("No timing"));
        assert!(empty.cloud.is_empty());
        let no_pass = estimate(&[total(120_000_000_000, 10, 10, false)], &ctx(18.0));
        assert!(no_pass.energy_wh.is_some());
        assert!(no_pass.wh_per_passed.is_none());
    }

    #[test]
    fn partial_timings_are_not_called_a_total_and_wall_clock_is_named() {
        let parts = TimingSample {
            eval_ns: Some(400_000_000),
            prompt_eval_ns: Some(100_000_000),
            prompt_tokens: Some(80),
            completion_tokens: Some(12),
            passed: true,
            ..TimingSample::default()
        };
        let parts_estimate = estimate(&[parts], &ctx(18.0));
        assert_eq!(parts_estimate.duration_basis, "parts");
        assert_eq!(parts_estimate.duration_ns, Some(500_000_000));
        assert!(
            parts_estimate
                .assumptions
                .iter()
                .any(|line| line.contains("not guessed"))
        );
        let wall = TimingSample {
            wall_ms: Some(2_000),
            passed: true,
            ..TimingSample::default()
        };
        let wall_estimate = estimate(&[wall], &ctx(18.0));
        assert_eq!(wall_estimate.duration_basis, "wall");
        assert!(
            wall_estimate
                .assumptions
                .iter()
                .any(|line| line.contains("wall-clock"))
        );
        assert!(wall_estimate.cloud.is_empty());
        let mixed = estimate(
            &[
                total(1_000_000_000, 1, 1, false),
                TimingSample {
                    wall_ms: Some(1_000),
                    ..TimingSample::default()
                },
            ],
            &ctx(18.0),
        );
        assert_eq!(mixed.duration_basis, "mixed");
    }

    #[test]
    fn a_missing_pass_duration_blanks_wh_per_pass() {
        let estimate = estimate(
            &[
                total(1_000_000_000, 10, 10, true),
                TimingSample {
                    passed: true,
                    ..TimingSample::default()
                },
            ],
            &ctx(18.0),
        );
        assert!(estimate.wh_per_passed.is_none());
        assert!(!estimate.complete);
        assert!(
            estimate
                .assumptions
                .iter()
                .any(|line| line.contains("left blank"))
        );
    }

    #[test]
    fn hosted_quote_uses_the_token_counts_and_the_dated_table() {
        let usd = cloud_usd(1_000_000, 1_000_000, 2.0, 8.0).unwrap();
        assert!((usd - 10.0).abs() < 1e-9);
        let estimate = estimate(&[total(1_000_000_000, 1_000_000, 0, false)], &ctx(18.0));
        let gpt = estimate
            .cloud
            .iter()
            .find(|quote| quote.id == "gpt-4.1")
            .unwrap();
        assert!((gpt.usd - 2.0).abs() < 1e-9, "{}", gpt.usd);
        assert!(gpt.source_url.starts_with("https://"));
        assert_eq!(estimate.price_as_of, "2025-12-02");
        assert!(
            estimate
                .assumptions
                .iter()
                .any(|line| line.contains("does not fetch"))
        );
    }

    #[test]
    fn price_table_rejects_bad_rows_and_executable_keys() {
        assert!(parse_prices(include_str!("../cost/prices.json")).is_ok());
        let err = parse_prices(r#"{"asOf":"2025-12-02","note":"n","models":[]}"#).unwrap_err();
        assert!(err.contains("at least one"), "{err}");
        let err = parse_prices(
            r#"{"asOf":"2025-12-02","note":"n","models":[{"id":"a","name":"A","provider":"P","inputPerMillionUsd":-1,"outputPerMillionUsd":1,"sourceUrl":"https://example.com","asOf":"2025-12-02"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("not a usable"), "{err}");
        let err = parse_prices(
            r#"{"asOf":"2025-12-02","note":"n","models":[{"id":"a","name":"A","provider":"P","inputPerMillionUsd":1,"outputPerMillionUsd":1,"sourceUrl":"http://example.com","asOf":"2025-12-02"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("https"), "{err}");
        let err = parse_prices(
            r#"{"asOf":"nope","note":"n","models":[{"id":"a","name":"A","provider":"P","inputPerMillionUsd":1,"outputPerMillionUsd":1,"sourceUrl":"https://example.com","asOf":"2025-12-02"}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("date"), "{err}");
        let dup = r#"{"asOf":"2025-12-02","note":"n","models":[
            {"id":"a","name":"A","provider":"P","inputPerMillionUsd":1,"outputPerMillionUsd":1,"sourceUrl":"https://example.com","asOf":"2025-12-02"},
            {"id":"a","name":"B","provider":"P","inputPerMillionUsd":1,"outputPerMillionUsd":1,"sourceUrl":"https://example.com","asOf":"2025-12-02"}
        ]}"#;
        assert!(parse_prices(dup).unwrap_err().contains("twice"));
        let err = parse_prices(r#"{"asOf":"2025-12-02","note":"n","command":"curl","models":[]}"#)
            .unwrap_err();
        assert!(err.contains("executable"), "{err}");
    }

    #[test]
    fn chip_table_prefers_the_longer_name_and_falls_back() {
        assert!(parse_chips(include_str!("../cost/chips.json")).is_ok());
        let (pro, note) = chip_default("Apple M3 Pro");
        assert!((pro - 18.0).abs() < 1e-9, "{pro}");
        assert!(note.contains("M3 Pro"), "{note}");
        assert!(note.to_lowercase().contains("not a measurement"));
        let (base, _) = chip_default("Apple M3");
        assert!((base - 14.0).abs() < 1e-9, "{base}");
        let (unknown, note) = chip_default("some other cpu");
        assert!((unknown - 18.0).abs() < 1e-9);
        assert!(note.contains("placeholder"), "{note}");
    }

    #[test]
    fn powermetrics_that_needs_admin_falls_back_to_the_chip_default() {
        let text = "powermetrics must be invoked as the superuser\n";
        let probe = interpret_powermetrics(text, false);
        assert!(
            probe.as_ref().unwrap_err().contains("administrator"),
            "{probe:?}"
        );
        let choice = resolve_power(None, "Apple M3 Pro", probe);
        assert_eq!(choice.source, "estimated");
        assert!((choice.watts - 18.0).abs() < 1e-9, "{}", choice.watts);
        assert!(
            choice.detail.to_lowercase().contains("estimate")
                || choice.detail.contains("Estimated"),
            "{}",
            choice.detail
        );
        assert!(choice.detail.contains("administrator"), "{}", choice.detail);

        let measured = interpret_powermetrics(
            "CPU Power: 12000 mW\nGPU Power: 4000 mW\nCombined Power (CPU + GPU + ANE): 18400 mW\n",
            true,
        )
        .unwrap();
        assert!((measured - 18.4).abs() < 1e-9, "{measured}");
        let choice = resolve_power(None, "Apple M3 Pro", Ok(measured));
        assert_eq!(choice.source, "measured");
        assert!((choice.watts - 18.4).abs() < 1e-9);

        let summed = interpret_powermetrics("CPU Power: 10 W\nGPU Power: 2.5 W\n", true).unwrap();
        assert!((summed - 12.5).abs() < 1e-9, "{summed}");

        let choice = resolve_power(Some(22.0), "Apple M3 Pro", Ok(18.4));
        assert_eq!(choice.source, "estimated");
        assert!((choice.watts - 22.0).abs() < 1e-9);
        assert!(choice.detail.contains("Settings"), "{}", choice.detail);
    }

    #[test]
    fn settings_round_trip_and_a_measured_sample_beats_the_chip_table() {
        let conn = crate::db::open_in_memory().unwrap();
        set_cost_settings(&conn, "", "", "").unwrap();
        let auto = context_from_conn(&conn);
        assert!((auto.usd_per_kwh - 0.16).abs() < 1e-9);
        assert_eq!(auto.power.source, "estimated");

        set_cost_settings(&conn, "22", "0.31", "").unwrap();
        let custom = context_from_conn(&conn);
        assert!((custom.power.watts - 22.0).abs() < 1e-9);
        assert!((custom.usd_per_kwh - 0.31).abs() < 1e-9);
        assert_eq!(custom.power.source, "estimated");
        assert!(set_cost_settings(&conn, "-4", "0.16", "").is_err());
        assert!(set_cost_settings(&conn, "10", "nope", "").is_err());
        assert!((context_from_conn(&conn).power.watts - 22.0).abs() < 1e-9);

        set_cost_settings(&conn, "", "0.16", "").unwrap();
        record_probe(
            &conn,
            Err("powermetrics needs administrator rights, so it was not used.".into()),
        )
        .unwrap();
        let fell_back = context_from_conn(&conn);
        assert_eq!(fell_back.power.source, "estimated");
        assert!(
            fell_back.power.detail.contains("administrator"),
            "{}",
            fell_back.power.detail
        );

        record_probe(&conn, Ok(21.5)).unwrap();
        let measured = context_from_conn(&conn);
        assert_eq!(measured.power.source, "measured");
        assert!(
            (measured.power.watts - 21.5).abs() < 1e-6,
            "{}",
            measured.power.watts
        );

        set_cost_settings(&conn, "9", "0.16", "").unwrap();
        let override_wins = context_from_conn(&conn);
        assert!((override_wins.power.watts - 9.0).abs() < 1e-9);
        assert_eq!(override_wins.power.source, "estimated");

        let stale = (chrono::Utc::now() - chrono::Duration::hours(30)).to_rfc3339();
        db::set_setting(&conn, SETTING_POWER_AUTO_AT, &stale).unwrap();
        set_cost_settings(&conn, "", "0.16", "").unwrap();
        let aged = context_from_conn(&conn);
        assert_eq!(aged.power.source, "estimated");
        assert!(
            aged.power.detail.contains("day old") || aged.power.detail.contains("chip"),
            "{}",
            aged.power.detail
        );
    }

    #[test]
    fn a_custom_price_table_is_stored_and_a_bad_one_is_refused() {
        let conn = crate::db::open_in_memory().unwrap();
        let mut table = bundled_prices().clone();
        table.models[0].input_per_million_usd = 1.25;
        let json = serde_json::to_string(&table).unwrap();
        set_cost_settings(&conn, "", "0.16", &json).unwrap();
        assert!(price_table_is_custom(&conn));
        let loaded = context_from_conn(&conn);
        assert!((loaded.prices.models[0].input_per_million_usd - 1.25).abs() < 1e-9);
        let err = set_cost_settings(&conn, "", "0.16", r#"{"command":"rm"}"#).unwrap_err();
        assert!(
            err.contains("executable") || err.contains("price table"),
            "{err}"
        );
        assert!(
            (context_from_conn(&conn).prices.models[0].input_per_million_usd - 1.25).abs() < 1e-9
        );
        set_cost_settings(
            &conn,
            "",
            "0.16",
            &serde_json::to_string(bundled_prices()).unwrap(),
        )
        .unwrap();
        assert!(!price_table_is_custom(&conn));
    }
}
