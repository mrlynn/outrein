//! Which new releases the app puts forward. Outrein people run models on their
//! own Macs, so a release is only featured when it runs there: it has a GGUF or
//! MLX version (or is in the Ollama library) and, at Q4_K_M, it fits in this
//! Mac's model memory with room for the cache. Among those, picks are ranked by
//! fit, popularity, an instruct or tool-use focus, and who published them.
//!
//! Everything here is pure, so tests feed it rows.

use crate::ollama;
use crate::releases::Release;

/// What a typical Outrein Mac has, for when this Mac's memory is unknown: 64 GB.
pub const AUDIENCE_RAM_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// A release scores at least this to be featured.
pub const FEATURE_MIN_SCORE: i32 = 40;

/// The memory the feed vets against: this Mac's model budget, or the share of
/// a typical 64 GB Mac when it is unknown. True when it is the typical one.
pub fn vet_budget(budget: Option<u64>) -> (u64, bool) {
    match budget.filter(|b| *b > 0) {
        Some(b) => (b, false),
        None => (ollama::unified_budget(AUDIENCE_RAM_BYTES), true),
    }
}

/// Weights at Q4_K_M plus room for the cache at an 8K window: 5%, at least 512 MB.
pub fn need_bytes(weights: u64) -> u64 {
    weights + (weights / 20).max(512 * 1024 * 1024)
}

/// Marks read from a repo's name, publisher and Hub tags.
pub fn flags_of(publisher: &str, name: &str, tags: &[String], community: bool) -> Vec<String> {
    let lower = name.to_ascii_lowercase();
    let who = publisher.to_ascii_lowercase();
    let parts: Vec<&str> = lower
        .split(['-', '_', '.', ' '])
        .filter(|p| !p.is_empty())
        .collect();
    let has_tag = |want: &str| tags.iter().any(|t| t.eq_ignore_ascii_case(want));
    let tag_prefix = |want: &str| {
        tags.iter()
            .any(|t| t.to_ascii_lowercase().starts_with(want))
    };
    let mut flags = Vec::new();

    const UNCENSORED: &[&str] = &[
        "uncensored",
        "abliterated",
        "abliteration",
        "heretic",
        "decensored",
        "unaligned",
        "dealigned",
        "unfiltered",
        "nsfw",
        "erotic",
        "lewd",
        "roleplay",
        "rp",
    ];
    if parts.iter().any(|p| UNCENSORED.contains(p))
        || [
            "uncensored",
            "abliterat",
            "obliterat",
            "dealign",
            "decensor",
        ]
        .iter()
        .any(|w| lower.contains(w) || who.contains(w))
        || has_tag("uncensored")
        || has_tag("abliterated")
        || has_tag("not-for-all-audiences")
    {
        flags.push("uncensored".into());
    }

    const MERGE: &[&str] = &[
        "merge",
        "merged",
        "slerp",
        "ties",
        "dare",
        "frankenmerge",
        "passthrough",
    ];
    if parts.iter().any(|p| MERGE.contains(p))
        || lower.contains("frankenmerge")
        || tag_prefix("base_model:merge:")
        || has_tag("merge")
        || has_tag("mergekit")
    {
        flags.push("merge".into());
    }

    if community && tag_prefix("base_model:finetune:") {
        flags.push("finetune".into());
    }

    let base = parts.last().is_some_and(|p| matches!(*p, "base" | "pt")) || parts.contains(&"base");
    if base {
        flags.push("base".into());
    }

    let instruct = parts.iter().any(|p| {
        matches!(
            *p,
            "instruct" | "it" | "chat" | "agent" | "coder" | "thinking" | "assistant"
        ) || p.ends_with("coder")
    }) || has_tag("conversational");
    if instruct && !base {
        flags.push("instruct".into());
    }

    if parts.iter().any(|p| {
        matches!(
            *p,
            "agent" | "agentic" | "tool" | "tools" | "function" | "fc"
        )
    }) || [
        "tool-use",
        "tool_use",
        "function-calling",
        "function_calling",
        "tool-calling",
        "agent",
    ]
    .iter()
    .any(|t| has_tag(t))
    {
        flags.push("tools".into());
    }
    flags
}

/// Quantized formats in a list of Hub tags and library names: `gguf`, `mlx`.
pub fn formats_in<'a>(
    rows: impl IntoIterator<Item = (&'a [String], Option<&'a str>)>,
) -> Vec<String> {
    let mut out = Vec::<String>::new();
    for (tags, library) in rows {
        for want in ["gguf", "mlx"] {
            let hit = tags.iter().any(|t| t.eq_ignore_ascii_case(want))
                || library.is_some_and(|l| l.eq_ignore_ascii_case(want));
            if hit && !out.iter().any(|f| f == want) {
                out.push(want.to_string());
            }
        }
    }
    out.sort();
    out
}

fn has(release: &Release, flag: &str) -> bool {
    release.flags.iter().any(|f| f == flag)
}

/// Rough points for how many people use it: downloads (or Ollama pulls) and likes.
fn popularity(release: &Release) -> i32 {
    let log = |n: Option<u64>| n.map_or(0.0, |n| ((n + 1) as f64).log10());
    let downloads = (3.0 * log(release.downloads)).min(15.0);
    let likes = (2.0 * log(release.likes)).min(5.0);
    (downloads + likes).round() as i32 + if release.trending { 5 } else { 0 }
}

/// The ranking score before the gates. Higher is a better pick for this Mac.
pub fn score(release: &Release, budget: u64) -> i32 {
    let mut s = 0;
    if let Some(weights) = release.estimate_bytes {
        let ratio = need_bytes(weights) as f64 / budget.max(1) as f64;
        s += if ratio <= 0.75 {
            40
        } else if ratio <= 1.0 {
            25
        } else {
            0
        };
        // A model that uses a fair share of the Mac beats a toy that uses none of it.
        if (0.15..=1.0).contains(&ratio) {
            s += 8;
        }
    }
    s += popularity(release);
    if release.source == "ollama" || !release.community {
        s += 10;
    }
    if has(release, "instruct") {
        s += 8;
    }
    if has(release, "tools") {
        s += 6;
    }
    if has(release, "base") {
        s -= 15;
    }
    if has(release, "merge") {
        s -= 25;
    }
    if has(release, "finetune") {
        s -= 10;
    }
    if has(release, "uncensored") {
        s -= 40;
    }
    s
}

fn gb(bytes: u64) -> String {
    // Binary GB, as the rest of the app shows sizes.
    let g = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if g >= 10.0 {
        format!("{g:.0} GB")
    } else {
        format!("{g:.1} GB")
    }
}

/// Sets `too_big`, `score`, `featured` and `vetting` on every row.
pub fn vet_all(releases: &mut [Release], budget: u64) {
    for r in releases.iter_mut() {
        vet(r, budget);
    }
}

pub fn vet(r: &mut Release, budget: u64) {
    r.score = score(r, budget);
    r.too_big = r.estimate_bytes.is_some_and(|w| need_bytes(w) > budget);
    let runs = r.source == "ollama" || r.formats.iter().any(|f| f == "gguf" || f == "mlx");
    let why_not = if r.too_big {
        Some(format!(
            "Too big for this Mac: about {} at Q4_K_M with cache, and {} is free for models.",
            gb(need_bytes(r.estimate_bytes.unwrap_or_default())),
            gb(budget)
        ))
    } else if r.estimate_bytes.is_none() {
        Some("Size unknown, so it is not featured.".into())
    } else if !runs && r.formats_checked {
        Some("No GGUF or MLX version yet, so Ollama and MLX cannot run it.".into())
    } else if !runs {
        Some("Not checked for a GGUF or MLX version yet.".into())
    } else if has(r, "uncensored") {
        Some("An uncensored or abliterated re-upload.".into())
    } else if has(r, "merge") {
        Some("A community merge.".into())
    } else if r.score < FEATURE_MIN_SCORE {
        Some("Fits, but ranks below the picks.".into())
    } else {
        None
    };
    r.featured = why_not.is_none();
    r.vetting = Some(why_not.unwrap_or_else(|| {
        let how = if r.source == "ollama" {
            "In the Ollama library".to_string()
        } else {
            format!(
                "Has a {} version",
                r.formats.join(" and ").to_ascii_uppercase()
            )
        };
        format!(
            "{how}, and fits this Mac: about {} of {} at Q4_K_M.",
            gb(need_bytes(r.estimate_bytes.unwrap_or_default())),
            gb(budget)
        )
    }));
}

/// The rows worth a network check, best first: not too big for the audience
/// ceiling and not flagged out, by score.
pub fn check_order(
    releases: &[Release],
    ceiling: u64,
    want: impl Fn(&Release) -> bool,
) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..releases.len())
        .filter(|&i| {
            let r = &releases[i];
            r.source == "huggingface"
                && want(r)
                && !has(r, "uncensored")
                && !has(r, "merge")
                && !r.estimate_bytes.is_some_and(|w| need_bytes(w) > ceiling)
        })
        .collect();
    idx.sort_by_key(|&i| -score(&releases[i], ceiling));
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    fn row(publisher: &str, name: &str, estimate_gb: Option<f64>) -> Release {
        Release {
            id: format!("hf:{publisher}/{name}"),
            repo: format!("{publisher}/{name}"),
            publisher: publisher.into(),
            name: name.into(),
            released_at: "2026-12-14T08:00:00Z".into(),
            kinds: vec![],
            parameter_label: None,
            estimate_bytes: estimate_gb.map(|g| (g * GB as f64) as u64),
            fit: None,
            downloads: Some(20_000),
            likes: Some(200),
            trending: false,
            community: false,
            license: None,
            source: "huggingface".into(),
            summary: None,
            pull_name: None,
            sizes: vec![],
            url: String::new(),
            flags: flags_of(publisher, name, &[], false),
            formats: vec!["gguf".into()],
            formats_checked: true,
            too_big: false,
            featured: false,
            score: 0,
            vetting: None,
        }
    }

    /// A 32 GB Mac: two thirds for models.
    fn mac32() -> u64 {
        ollama::unified_budget(32 * 1024 * 1024 * 1024)
    }

    #[test]
    fn a_763b_upload_is_never_featured() {
        let mut r = row(
            "dealignai",
            "DeepSeek-V4.1-Flash-1214-UNCENSORED",
            Some(420.0),
        );
        r.community = true;
        r.trending = true;
        r.downloads = Some(900_000);
        vet(&mut r, mac32());
        assert!(r.too_big);
        assert!(!r.featured);
        assert!(r.flags.contains(&"uncensored".to_string()));
        assert!(
            r.vetting
                .as_deref()
                .unwrap()
                .starts_with("Too big for this Mac")
        );
    }

    #[test]
    fn features_a_lab_coder_that_fits() {
        let mut r = row("Qwen", "Qwen4-Coder-30B-A3B-Instruct", Some(19.1));
        vet(&mut r, mac32());
        assert!(!r.too_big, "{:?}", r.vetting);
        assert!(r.featured, "{:?} score {}", r.vetting, r.score);
    }

    #[test]
    fn needs_a_runnable_version() {
        let mut r = row("Qwen", "Qwen4-8B-Instruct", Some(5.0));
        r.formats.clear();
        vet(&mut r, mac32());
        assert!(!r.featured);
        assert!(r.vetting.as_deref().unwrap().contains("No GGUF or MLX"));
        r.formats_checked = false;
        vet(&mut r, mac32());
        assert!(!r.featured);
    }

    #[test]
    fn unknown_size_is_listed_but_not_featured() {
        let mut r = row("Qwen", "Qwen4-Next-Instruct", None);
        vet(&mut r, mac32());
        assert!(!r.too_big);
        assert!(!r.featured);
    }

    #[test]
    fn obliterated_means_abliterated() {
        let flags = flags_of("someone", "Qwen4-35B-A3B-OBLITERATED-GGUF", &[], true);
        assert!(flags.contains(&"uncensored".to_string()));
    }

    #[test]
    fn uncensored_and_merges_lose() {
        let mut clean = row("someone", "Qwen4-8B-Instruct", Some(5.0));
        clean.community = true;
        let mut dirty = row("someone", "Qwen4-8B-Instruct-abliterated", Some(5.0));
        dirty.community = true;
        let mut merge = row("someone", "Qwen4-8B-SLERP-merge", Some(5.0));
        merge.community = true;
        for r in [&mut clean, &mut dirty, &mut merge] {
            vet(r, mac32());
        }
        assert!(clean.score > dirty.score + 30);
        assert!(clean.score > merge.score + 20);
        assert!(!dirty.featured && !merge.featured);
    }

    #[test]
    fn reads_flags() {
        let tags = vec![
            "base_model:finetune:Qwen/Qwen4-8B".to_string(),
            "function-calling".to_string(),
        ];
        let f = flags_of("someone", "Qwen4-8B-Instruct", &tags, true);
        assert!(f.contains(&"finetune".to_string()));
        assert!(f.contains(&"tools".to_string()));
        assert!(f.contains(&"instruct".to_string()));
        assert_eq!(
            flags_of("Qwen", "Qwen4-8B-Base", &[], false),
            vec!["base".to_string()]
        );
        assert_eq!(
            flags_of("google", "gemma-4-12b-it", &[], false),
            vec!["instruct".to_string()]
        );
        assert!(
            flags_of("dealignai", "DeepSeek-V4", &[], true).contains(&"uncensored".to_string())
        );
        // "rp" inside a word is not roleplay.
        assert!(!flags_of("x", "Sharp-7B", &[], true).contains(&"uncensored".to_string()));
    }

    #[test]
    fn reads_formats_from_quantized_versions() {
        let a = vec!["gguf".to_string()];
        let b = vec!["safetensors".to_string()];
        let found = formats_in([(a.as_slice(), None), (b.as_slice(), Some("mlx"))]);
        assert_eq!(found, vec!["gguf".to_string(), "mlx".to_string()]);
    }

    #[test]
    fn unknown_memory_uses_a_typical_64_gb_mac() {
        let (b, guessed) = vet_budget(None);
        assert!(guessed);
        assert_eq!(b, ollama::unified_budget(AUDIENCE_RAM_BYTES));
        assert_eq!(vet_budget(Some(10)), (10, false));
    }

    #[test]
    fn a_bigger_share_of_the_mac_ranks_above_a_toy() {
        let mut toy = row("Qwen", "Qwen4-0.6B-Instruct", Some(0.5));
        let mut mid = row("Qwen", "Qwen4-14B-Instruct", Some(9.0));
        vet(&mut toy, mac32());
        vet(&mut mid, mac32());
        assert!(mid.score > toy.score);
    }
}
