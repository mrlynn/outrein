//! Poetry Assistant tools. Meter comes from `prosody.rs`; the model never counts.

use rusqlite::Connection;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::llmjson;
use crate::prosody::{self, AnalyzeInput};
use crate::recipes::{self, POETRY_ID};

pub const TOOLS: &[&str] = &[
    "set_poem_intent",
    "set_poem_form",
    "analyze_meter",
    "build_stanza_map",
    "propose_arc_edits",
    "apply_edit",
    "export_poem",
];

/// Working draft saved from the latest meter scan, so the studio can show it
/// before the stanza map exists.
pub const DRAFT_SCAN: &str = "DraftScan";

pub fn tool_defs() -> Vec<Value> {
    vec![
        def(
            "set_poem_intent",
            "Save the poem's intent: recipient, occasion, tone, takeaway, and private details. Advances the Intent stage.",
            json!({
                "type": "object",
                "required": ["recipient", "takeaway"],
                "properties": {
                    "recipient": { "type": "string" },
                    "occasion": { "type": "string" },
                    "tone": { "type": "string" },
                    "takeaway": { "type": "string" },
                    "private_details": { "type": "array", "items": { "type": "string" } },
                    "form_preset": { "type": "string" }
                }
            }),
        ),
        def(
            "set_poem_form",
            "Lock the poem's form: common_meter, ballad, quatrain, or free_verse. Call this once the shape is chosen. Advances the Form stage.",
            json!({
                "type": "object",
                "required": ["form"],
                "properties": {
                    "form": { "type": "string", "description": "common_meter, ballad, quatrain, or free_verse" }
                }
            }),
        ),
        def(
            "analyze_meter",
            "Deterministic meter, stress and rhyme scan. Always call this instead of counting syllables. Pass the whole draft, one line per item. Scan at most twice in a turn, then show the person the draft. Returns beat strips and plain-English hints. The studio keeps the latest scan.",
            json!({
                "type": "object",
                "required": ["lines"],
                "properties": {
                    "lines": { "type": "array", "items": { "type": "string" } },
                    "target_pattern": { "type": "array", "items": { "type": "integer" } },
                    "target_rhyme": { "type": "string" },
                    "form": { "type": "string" }
                }
            }),
        ),
        def(
            "build_stanza_map",
            "Save up to six stanzas into the stanza map. Each stanza is scanned with analyze_meter automatically.",
            json!({
                "type": "object",
                "required": ["stanzas"],
                "properties": {
                    "movements": { "type": "array" },
                    "threads": { "type": "array", "items": { "type": "string" } },
                    "stanzas": { "type": "array" }
                }
            }),
        ),
        def(
            "propose_arc_edits",
            "Queue two to four structural edits (cut, move, vary_refrain, reword_opening, rewrite). Each proposed line is checked with analyze_meter.",
            json!({
                "type": "object",
                "required": ["edits"],
                "properties": { "edits": { "type": "array" } }
            }),
        ),
        def(
            "apply_edit",
            "Apply an approved edit to the stanza map and keep a revision snapshot. Asks the person first.",
            json!({
                "type": "object",
                "properties": {
                    "index": { "type": "integer" },
                    "text": { "type": "string" }
                }
            }),
        ),
        def(
            "export_poem",
            "Render the finished poem as SMS plain text or a printable card. Deterministic.",
            json!({
                "type": "object",
                "properties": {
                    "format": { "type": "string", "description": "sms or card" },
                    "title": { "type": "string" }
                }
            }),
        ),
    ]
}

fn def(name: &str, description: &str, parameters: Value) -> Value {
    json!({
        "type": "function",
        "function": { "name": name, "description": description, "parameters": parameters }
    })
}

pub fn default_permission(name: &str) -> crate::tools::Permission {
    match name {
        "apply_edit" => crate::tools::Permission::Ask,
        _ => crate::tools::Permission::Allow,
    }
}

/// Chat text is not an approval. Cards are the only way to apply a queued edit.
pub const EDITS_AWAIT_CARDS: &str = "These edits are waiting on the approval cards. Ask the person to Approve or Reject each card. Do not call apply_edit until every card is resolved.";

/// True when arc edits are queued and the run is waiting on the cards.
pub fn edits_await_cards(conn: &Connection, conv: &str) -> bool {
    let Ok(run_id) = run_id_for(conn, conv) else {
        return false;
    };
    let Ok(run) = recipes::get_run(conn, &run_id) else {
        return false;
    };
    if run.status != "waiting_approval" {
        return false;
    }
    recipes::artifact(conn, &run_id, "PendingEdit")
        .ok()
        .flatten()
        .and_then(|pending| {
            pending
                .get("edits")
                .and_then(|edits| edits.as_array())
                .map(|edits| !edits.is_empty())
        })
        .unwrap_or(false)
}

fn run_id_for(conn: &Connection, conv: &str) -> AppResult<String> {
    recipes::run_for_conversation(conn, conv)?
        .filter(|r| r.recipe_id == POETRY_ID)
        .map(|r| r.id)
        .ok_or_else(|| AppError::Other("this chat is not a Poetry Assistant run".into()))
}

fn form_of(conn: &Connection, run_id: &str) -> String {
    recipes::get_run(conn, run_id)
        .ok()
        .and_then(|r| {
            r.params
                .get("form_preset")
                .and_then(|v| v.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "common_meter".into())
}

fn pattern_for(form: &str) -> Vec<u8> {
    match form {
        "quatrain" => vec![8, 8, 8, 8],
        "free_verse" => vec![],
        _ => vec![8, 6, 8, 6],
    }
}

fn rhyme_for(form: &str) -> &'static str {
    match form {
        "quatrain" => "ABAB",
        "free_verse" => "",
        "ballad" => "ABCB",
        _ => "ABCB",
    }
}

fn scan_text(text: &str, form: &str) -> Value {
    let report = prosody::analyze_text(text, form);
    serde_json::to_value(report).unwrap_or(Value::Null)
}

/// Sample used by Preview: one stanza on the beat, then a draft with two
/// lines off the form and a rhyme miss, so the strip can show those states.
pub fn preview_sample() -> &'static str {
    "The morning light across the bay\n\
     Still holds the turning tide\n\
     I kept the words I could not say\n\
     And walked the road beside\n\
     \n\
     You left a cup beside the stair\n\
     The tea gone cold\n\
     I learned the shape of missing there beside the glass\n\
     And named the empty chair"
}

pub fn seed_preview(conn: &Connection, run_id: &str) -> AppResult<()> {
    let form = form_of(conn, run_id);
    let intent = json!({
        "recipient": "a friend",
        "occasion": "preview",
        "tone": "quiet",
        "takeaway": "I kept the words I could not say",
        "private_details": ["the cup beside the stair"]
    });
    recipes::save_artifact(conn, run_id, "intent", "PoemIntent", &intent)?;
    let sample = preview_sample();
    let report = scan_text(sample, &form);
    let poem_form = json!({
        "preset": form,
        "meter_pattern": pattern_for(&form),
        "rhyme_scheme": rhyme_for(&form),
        "initial_meter_report": report
    });
    recipes::save_artifact(conn, run_id, "form", "PoemForm", &poem_form)?;
    let stanzas = stanzas_from_text(sample, &form);
    let map = json!({
        "movements": [
            { "id": "m1", "label": "Morning" },
            { "id": "m2", "label": "The stair" }
        ],
        "threads": ["morning", "words left unsaid", "missing"],
        "stanzas": stanzas
    });
    recipes::save_artifact(conn, run_id, "stanza_map", "StanzaMap", &map)?;
    recipes::set_stage(conn, run_id, "stanza_map")?;
    Ok(())
}

fn stanzas_from_text(text: &str, form: &str) -> Vec<Value> {
    let blocks: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .collect();
    blocks
        .iter()
        .enumerate()
        .map(|(i, block)| {
            let opening = block.lines().next().unwrap_or("").to_string();
            json!({
                "index": i,
                "opening_line": opening,
                "full_text": block,
                "movement_id": if i == 0 { "m1" } else { "m2" },
                "what_it_says": opening,
                "threads": if i == 0 { json!(["morning", "words left unsaid"]) } else { json!(["missing"]) },
                "meter_report": scan_text(block, form)
            })
        })
        .collect()
}

fn assembled_poem(map: &Value) -> String {
    map.get("stanzas")
        .and_then(|s| s.as_array())
        .map(|stanzas| {
            stanzas
                .iter()
                .filter_map(|s| s.get("full_text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .unwrap_or_default()
}

pub fn export_sms(title: &str, body: &str) -> String {
    let mut out = String::new();
    if !title.trim().is_empty() {
        out.push_str(title.trim());
        out.push_str("\n\n");
    }
    out.push_str(body.trim());
    out.push('\n');
    out
}

pub fn export_card(title: &str, body: &str) -> String {
    let escaped_title = html_escape(title);
    let lines: String = body
        .lines()
        .map(|l| {
            if l.trim().is_empty() {
                "<p class=\"gap\"></p>".into()
            } else {
                format!("<p>{}</p>", html_escape(l))
            }
        })
        .collect();
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{escaped_title}</title>\
         <style>@page {{ size: 5in 7in; margin: 0.6in; }} \
         body {{ font-family: 'Iowan Old Style', Palatino, 'Palatino Linotype', serif; \
         color: #1d1d1f; background: #fbfaf7; }} \
         h1 {{ font-weight: 500; font-size: 18pt; letter-spacing: -0.02em; }} \
         p {{ margin: 0 0 0.15em; font-size: 12.5pt; line-height: 1.45; }} \
         p.gap {{ height: 0.7em; }}</style></head>\
         <body><h1>{escaped_title}</h1>{lines}</body></html>"
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn parse_args(args: &Value) -> Value {
    if args.is_object() {
        return args.clone();
    }
    if let Some(s) = args.as_str()
        && let Some(v) = llmjson::extract(s, &[])
    {
        return v;
    }
    args.clone()
}

fn lines_from_args(args: &Value) -> Vec<String> {
    if let Some(a) = args.get("lines").and_then(|v| v.as_array()) {
        return a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
    }
    if let Some(s) = args.get("lines").and_then(|v| v.as_str()) {
        return vec![s.to_string()];
    }
    if let Some(s) = args.get("text").and_then(|v| v.as_str()) {
        return vec![s.to_string()];
    }
    Vec::new()
}

fn draft_score(report: &prosody::MeterReport) -> (usize, usize) {
    let off = report.lines.iter().filter(|l| l.status == "off").count();
    let close = report.lines.iter().filter(|l| l.status == "close").count();
    (off, close)
}

fn save_draft_scan(
    conn: &Connection,
    run_id: &str,
    form: &str,
    report: &prosody::MeterReport,
) -> AppResult<()> {
    let incoming = serde_json::to_value(report).unwrap_or(Value::Null);
    if let Some(prev) = recipes::artifact(conn, run_id, DRAFT_SCAN)?
        && let Some(old) = prev.get("meter_report").or_else(|| prev.get("meterReport"))
        && let Ok(old_report) = serde_json::from_value::<prosody::MeterReport>(old.clone())
        && draft_score(&old_report) < draft_score(report)
    {
        return Ok(());
    }
    let payload = json!({
        "form": form,
        "lines": report.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>(),
        "meter_report": incoming
    });
    recipes::save_artifact(conn, run_id, "form", DRAFT_SCAN, &payload)?;
    Ok(())
}

fn save_form(
    conn: &Connection,
    data_dir: &std::path::Path,
    run_id: &str,
    form: &str,
) -> AppResult<()> {
    let poem_form = json!({
        "preset": form,
        "meter_pattern": pattern_for(form),
        "rhyme_scheme": rhyme_for(form),
        "initial_meter_report": recipes::artifact(conn, run_id, DRAFT_SCAN)?
            .and_then(|d| d.get("meter_report").cloned())
            .unwrap_or(Value::Null)
    });
    recipes::save_artifact(conn, run_id, "form", "PoemForm", &poem_form)?;
    recipes::try_advance(conn, data_dir, run_id)?;
    Ok(())
}

pub fn run(
    conn: &Connection,
    data_dir: &std::path::Path,
    conv: &str,
    name: &str,
    args: &Value,
) -> (bool, String) {
    match run_inner(conn, data_dir, conv, name, args) {
        Ok(text) => (true, text),
        Err(e) => (false, format!("Error: {e}")),
    }
}

fn run_inner(
    conn: &Connection,
    data_dir: &std::path::Path,
    conv: &str,
    name: &str,
    args: &Value,
) -> AppResult<String> {
    let args = parse_args(args);
    let run_id = run_id_for(conn, conv)?;
    let form = form_of(conn, &run_id);
    match name {
        "analyze_meter" => {
            let lines = lines_from_args(&args);
            let scan_form = args
                .get("form")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or(form);
            let input = AnalyzeInput {
                lines,
                target_pattern: args.get("target_pattern").and_then(|v| {
                    v.as_array().map(|a| {
                        a.iter()
                            .filter_map(|n| n.as_u64().map(|n| n as u8))
                            .collect()
                    })
                }),
                target_rhyme: args
                    .get("target_rhyme")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                form: Some(scan_form.clone()),
            };
            let report = prosody::analyze_meter(&input);
            save_draft_scan(conn, &run_id, &scan_form, &report)?;
            Ok(prosody::format_report(&report))
        }
        "set_poem_form" => {
            let chosen = args
                .get("form")
                .or_else(|| args.get("form_preset"))
                .or_else(|| args.get("preset"))
                .and_then(|v| v.as_str())
                .unwrap_or("common_meter");
            let chosen = match chosen {
                "ballad" | "Ballad" => "ballad",
                "quatrain" | "Quatrain" => "quatrain",
                "free_verse" | "free verse" | "Free verse" => "free_verse",
                _ => "common_meter",
            };
            save_form(conn, data_dir, &run_id, chosen)?;
            Ok("Saved the poem's form.".into())
        }
        "set_poem_intent" => {
            let intent = json!({
                "recipient": args.get("recipient").and_then(|v| v.as_str()).unwrap_or(""),
                "occasion": args.get("occasion").and_then(|v| v.as_str()).unwrap_or(""),
                "tone": args.get("tone").and_then(|v| v.as_str()).unwrap_or(""),
                "takeaway": args.get("takeaway").and_then(|v| v.as_str()).unwrap_or(""),
                "private_details": args.get("private_details").cloned().unwrap_or(json!([]))
            });
            recipes::save_artifact(conn, &run_id, "intent", "PoemIntent", &intent)?;
            recipes::try_advance(conn, data_dir, &run_id)?;
            if let Some(preset) = args.get("form_preset").and_then(|v| v.as_str()) {
                save_form(conn, data_dir, &run_id, preset)?;
            }
            Ok("Saved the poem's intent.".into())
        }
        "build_stanza_map" => {
            let mut map = recipes::artifact(conn, &run_id, "StanzaMap")?
                .unwrap_or(json!({ "movements": [], "threads": [], "stanzas": [] }));
            if let Some(m) = args.get("movements") {
                map["movements"] = m.clone();
            }
            if let Some(t) = args.get("threads") {
                map["threads"] = t.clone();
            }
            let incoming = args
                .get("stanzas")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if incoming.len() > 6 {
                return Err(AppError::Other(
                    "save at most six stanzas in one call".into(),
                ));
            }
            let mut stanzas = map
                .get("stanzas")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for raw in incoming {
                let text = raw
                    .get("full_text")
                    .or_else(|| raw.get("fullText"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let index = raw
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(stanzas.len() as u64) as usize;
                let opening = text.lines().next().unwrap_or("").to_string();
                let stanza = json!({
                    "index": index,
                    "opening_line": raw.get("opening_line").or_else(|| raw.get("openingLine")).and_then(|v| v.as_str()).unwrap_or(&opening),
                    "full_text": text,
                    "movement_id": raw.get("movement_id").or_else(|| raw.get("movementId")).cloned().unwrap_or(json!("m1")),
                    "what_it_says": raw.get("what_it_says").or_else(|| raw.get("whatItSays")).cloned().unwrap_or(json!(opening)),
                    "threads": raw.get("threads").cloned().unwrap_or(json!([])),
                    "meter_report": scan_text(&text, &form)
                });
                if let Some(slot) = stanzas
                    .iter()
                    .position(|s| s.get("index").and_then(|v| v.as_u64()) == Some(index as u64))
                {
                    stanzas[slot] = stanza;
                } else {
                    stanzas.push(stanza);
                }
            }
            stanzas.sort_by_key(|s| s.get("index").and_then(|v| v.as_u64()).unwrap_or(0));
            map["stanzas"] = json!(stanzas);
            recipes::save_artifact(conn, &run_id, "stanza_map", "StanzaMap", &map)?;
            recipes::try_advance(conn, data_dir, &run_id)?;
            Ok("Saved the stanza map.".into())
        }
        "propose_arc_edits" => {
            let edits = args.get("edits").cloned().unwrap_or(json!([]));
            let mut checked = Vec::new();
            if let Some(list) = edits.as_array() {
                for e in list {
                    let mut item = e.clone();
                    // analyze_meter returns prose, and a partial object crashes the strip.
                    // Keep a report only when we scanned the proposed lines ourselves.
                    if let Some(obj) = item.as_object_mut() {
                        obj.remove("meter_report");
                        obj.remove("meterReport");
                    }
                    if let Some(text) = e
                        .get("proposed_text")
                        .or_else(|| e.get("proposedText"))
                        .and_then(|v| v.as_str())
                    {
                        item["meter_report"] = scan_text(text, &form);
                    }
                    checked.push(item);
                }
            }
            let pending = json!({ "edits": checked });
            recipes::save_artifact(conn, &run_id, "arc_shaping", "PendingEdit", &pending)?;
            recipes::set_status(conn, &run_id, "waiting_approval")?;
            Ok("Queued the proposed edits for approval.".into())
        }
        "apply_edit" => {
            if edits_await_cards(conn, conv) {
                return Err(AppError::Other(EDITS_AWAIT_CARDS.into()));
            }
            apply_pending(
                conn,
                data_dir,
                &run_id,
                args.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
                args.get("text").and_then(|v| v.as_str()),
            )
        }
        "export_poem" => {
            let map = recipes::artifact(conn, &run_id, "ShapedMap")?
                .or(recipes::artifact(conn, &run_id, "StanzaMap")?)
                .unwrap_or(json!({}));
            let body = assembled_poem(&map);
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Poem");
            let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("sms");
            let report = scan_text(&body, &form);
            let sms = export_sms(title, &body);
            let card = export_card(title, &body);
            let final_poem = json!({
                "title": title,
                "clean_sms_text": sms,
                "printable_card_html": card,
                "final_meter_summary": report
            });
            recipes::save_artifact(conn, &run_id, "polish", "FinalPoem", &final_poem)?;
            recipes::try_advance(conn, data_dir, &run_id)?;
            if format == "card" { Ok(card) } else { Ok(sms) }
        }
        other => Err(AppError::Other(format!("unknown poetry tool `{other}`"))),
    }
}

pub fn apply_pending(
    conn: &Connection,
    data_dir: &std::path::Path,
    run_id: &str,
    index: usize,
    edited: Option<&str>,
) -> AppResult<String> {
    let pending = recipes::artifact(conn, run_id, "PendingEdit")?
        .ok_or_else(|| AppError::Other("no edit is waiting".into()))?;
    let edits = pending
        .get("edits")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let edit = edits
        .get(index)
        .ok_or_else(|| AppError::Other("that proposal is gone".into()))?;
    let mut map = recipes::artifact(conn, run_id, "StanzaMap")?.unwrap_or(json!({ "stanzas": [] }));
    let snapshot = map.clone();
    apply_to_map(&mut map, edit, edited, &form_of(conn, run_id));
    recipes::save_revision(
        conn,
        run_id,
        "arc_shaping",
        edit.get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("rewrite"),
        edit.get("rationale").and_then(|v| v.as_str()).unwrap_or(""),
        edit,
        &snapshot,
    )?;
    recipes::save_artifact(conn, run_id, "stanza_map", "StanzaMap", &map)?;
    recipes::save_artifact(conn, run_id, "arc_shaping", "ShapedMap", &map)?;
    let mut rest = edits;
    if index < rest.len() {
        rest.remove(index);
    }
    if rest.is_empty() {
        recipes::save_artifact(
            conn,
            run_id,
            "arc_shaping",
            "PendingEdit",
            &json!({ "edits": [] }),
        )?;
        recipes::set_status(conn, run_id, "in_progress")?;
        recipes::try_advance(conn, data_dir, run_id)?;
    } else {
        recipes::save_artifact(
            conn,
            run_id,
            "arc_shaping",
            "PendingEdit",
            &json!({ "edits": rest }),
        )?;
    }
    Ok("Applied the edit and kept a revision.".into())
}

/// Applies every waiting edit, last first, so earlier indexes stay valid.
pub fn apply_all_pending(
    conn: &Connection,
    data_dir: &std::path::Path,
    run_id: &str,
) -> AppResult<String> {
    loop {
        let pending = recipes::artifact(conn, run_id, "PendingEdit")?
            .ok_or_else(|| AppError::Other("no edit is waiting".into()))?;
        let n = pending
            .get("edits")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if n == 0 {
            return Ok("Applied every waiting edit.".into());
        }
        apply_pending(conn, data_dir, run_id, n - 1, None)?;
    }
}

pub fn reject_pending(conn: &Connection, run_id: &str, index: usize) -> AppResult<()> {
    let pending = recipes::artifact(conn, run_id, "PendingEdit")?.unwrap_or(json!({ "edits": [] }));
    let mut rest = pending
        .get("edits")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if index < rest.len() {
        rest.remove(index);
    }
    recipes::save_artifact(
        conn,
        run_id,
        "arc_shaping",
        "PendingEdit",
        &json!({ "edits": rest }),
    )?;
    if rest.is_empty() {
        recipes::set_status(conn, run_id, "in_progress")?;
    }
    Ok(())
}

pub fn restore_revision(conn: &Connection, run_id: &str, revision_id: &str) -> AppResult<()> {
    let rev = recipes::revisions(conn, run_id)?
        .into_iter()
        .find(|r| r.id == revision_id)
        .ok_or_else(|| AppError::Other("no such revision".into()))?;
    recipes::save_artifact(conn, run_id, "stanza_map", "StanzaMap", &rev.snapshot)?;
    recipes::save_artifact(conn, run_id, "arc_shaping", "ShapedMap", &rev.snapshot)?;
    Ok(())
}

fn apply_to_map(map: &mut Value, edit: &Value, edited: Option<&str>, form: &str) {
    let action = edit
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("rewrite");
    let target = edit
        .get("target_stanza_index")
        .or_else(|| edit.get("targetStanzaIndex"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let mut stanzas = map
        .get("stanzas")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    match action {
        "cut" => {
            if target < stanzas.len() {
                stanzas.remove(target);
            }
        }
        "move" => {
            if target < stanzas.len() {
                let item = stanzas.remove(target);
                let to = edit
                    .get("move_to_index")
                    .or_else(|| edit.get("moveToIndex"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let to = to.min(stanzas.len());
                stanzas.insert(to, item);
            }
        }
        _ => {
            if target < stanzas.len() {
                let text = edited
                    .map(str::to_string)
                    .or_else(|| {
                        edit.get("proposed_text")
                            .or_else(|| edit.get("proposedText"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_default();
                if !text.is_empty() {
                    stanzas[target]["full_text"] = json!(text);
                    stanzas[target]["opening_line"] = json!(text.lines().next().unwrap_or(""));
                    stanzas[target]["meter_report"] = scan_text(&text, form);
                }
            }
        }
    }
    for (i, s) in stanzas.iter_mut().enumerate() {
        s["index"] = json!(i);
    }
    map["stanzas"] = json!(stanzas);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::recipes;

    #[test]
    fn preview_sample_scans_with_off_beat_lines_and_a_rhyme_miss() {
        let sample = preview_sample();
        let blocks: Vec<&str> = sample.split("\n\n").map(str::trim).collect();
        assert_eq!(blocks.len(), 2);
        let first = prosody::analyze_text(blocks[0], "common_meter");
        assert_eq!(first.lines.len(), 4);
        assert!(
            first.lines.iter().all(|l| l.status == "ok"),
            "{:?}",
            first
                .lines
                .iter()
                .map(|l| (&l.text, &l.status, l.syllables))
                .collect::<Vec<_>>()
        );
        assert_eq!(first.rhyme.status, "ok");

        let second = prosody::analyze_text(blocks[1], "common_meter");
        assert_eq!(second.lines.len(), 4);
        let off: Vec<_> = second
            .lines
            .iter()
            .filter(|l| l.status == "off")
            .map(|l| l.text.as_str())
            .collect();
        assert_eq!(
            off,
            vec![
                "The tea gone cold",
                "I learned the shape of missing there beside the glass"
            ]
        );
        assert_eq!(second.lines[1].hint, "This line runs short for the form.");
        assert_eq!(
            second.lines[2].hint,
            "This line is off the pattern for the form."
        );
        assert_eq!(second.rhyme.status, "off");
        assert_eq!(
            second.rhyme.hint,
            "The line endings do not follow the rhyme scheme."
        );
        assert!(
            second
                .lines
                .iter()
                .all(|l| !l.hint.chars().any(|c| c.is_ascii_digit()))
        );
    }

    #[test]
    fn export_sms_has_no_metadata() {
        let sms = export_sms("For you", "A line\n\nAnother");
        assert!(sms.contains("For you"));
        assert!(!sms.contains("syllable"));
    }

    #[test]
    fn poetry_tools_run_on_a_preview() {
        let conn = db::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let view = recipes::start_run(
            &conn,
            &dir,
            recipes::POETRY_ID,
            "preview",
            json!({}),
            None,
            None,
            None,
        )
        .unwrap();
        let (ok, out) = run(
            &conn,
            &dir,
            &view.run.conversation_id,
            "analyze_meter",
            &json!({ "lines": ["Amazing grace how sweet the sound"] }),
        );
        assert!(ok, "{out}");
        assert!(out.contains("sits on the beat"));
        assert!(!out.chars().any(|c| c.is_ascii_digit()));
        let run_id = recipes::run_for_conversation(&conn, &view.run.conversation_id)
            .unwrap()
            .unwrap()
            .id;
        let draft = recipes::artifact(&conn, &run_id, DRAFT_SCAN)
            .unwrap()
            .expect("scan lands in the studio draft");
        assert!(draft["meter_report"]["lines"].is_array());
    }

    #[test]
    fn analyze_meter_keeps_the_better_draft_and_set_form_advances() {
        let conn = db::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let view = recipes::start_run(
            &conn,
            &dir,
            recipes::POETRY_ID,
            "full",
            json!({ "entry_mode": "new_idea", "form_preset": "common_meter" }),
            None,
            None,
            None,
        )
        .unwrap();
        let conv = view.run.conversation_id.clone();
        let run_id = view.run.id.clone();
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "set_poem_intent",
            &json!({ "recipient": "a friend", "takeaway": "keep the quiet" }),
        );
        assert!(ok, "{out}");
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "analyze_meter",
            &json!({ "lines": ["Still holds the turning tide"] }),
        );
        assert!(ok, "{out}");
        assert!(out.contains("sits on the beat"), "{out}");
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "set_poem_form",
            &json!({ "form": "common_meter" }),
        );
        assert!(ok, "{out}");
        let after = recipes::get_run(&conn, &run_id).unwrap();
        assert_eq!(after.current_stage, "stanza_map");
        let (ok, _) = run(
            &conn,
            &dir,
            &conv,
            "analyze_meter",
            &json!({ "lines": ["Too short"] }),
        );
        assert!(ok);
        let draft = recipes::artifact(&conn, &run_id, DRAFT_SCAN)
            .unwrap()
            .unwrap();
        let kept = draft["lines"][0].as_str().unwrap();
        assert_eq!(kept, "Still holds the turning tide");
    }

    fn waiting_run() -> (rusqlite::Connection, std::path::PathBuf, String, String) {
        let conn = db::open_in_memory().unwrap();
        let dir = std::env::temp_dir();
        let view = recipes::start_run(
            &conn,
            &dir,
            recipes::POETRY_ID,
            "full",
            json!({ "entry_mode": "new_idea", "form_preset": "common_meter" }),
            Some("ollama::qwen4:latest".into()),
            None,
            None,
        )
        .unwrap();
        let conv = view.run.conversation_id.clone();
        let run_id = view.run.id.clone();
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "build_stanza_map",
            &json!({
                "stanzas": [{
                    "index": 0,
                    "full_text": "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside"
                }]
            }),
        );
        assert!(ok, "{out}");
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "propose_arc_edits",
            &json!({
                "edits": [
                    {
                        "action": "rewrite",
                        "target_stanza_index": 0,
                        "proposed_text": "A quieter opening line\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside",
                        "rationale": "Open more quietly.",
                        "meter_report": "The strip shows how the line sits."
                    },
                    {
                        "action": "cut",
                        "target_stanza_index": 0,
                        "rationale": "Drop the stanza.",
                        "meter_report": { "detectedForm": "common_meter" }
                    }
                ]
            }),
        );
        assert!(ok, "{out}");
        recipes::set_stage(&conn, &run_id, "arc_shaping").unwrap();
        (conn, dir, conv, run_id)
    }

    #[test]
    fn propose_drops_a_meter_report_the_strip_cannot_draw() {
        let (conn, _dir, _conv, run_id) = waiting_run();
        let pending = recipes::artifact(&conn, &run_id, "PendingEdit")
            .unwrap()
            .unwrap();
        let edits = pending["edits"].as_array().unwrap();
        assert!(edits[0]["meter_report"]["lines"].is_array());
        assert!(edits[1].get("meter_report").is_none());
        let run = recipes::get_run(&conn, &run_id).unwrap();
        assert_eq!(run.status, "waiting_approval");
        assert_eq!(run.current_stage, "arc_shaping");
    }

    #[test]
    fn apply_edit_while_cards_wait_returns_an_error_and_leaves_the_map() {
        let (conn, dir, conv, run_id) = waiting_run();
        let before = recipes::artifact(&conn, &run_id, "StanzaMap").unwrap();
        let (ok, out) = run(
            &conn,
            &dir,
            &conv,
            "apply_edit",
            &json!({ "index": 0, "text": "Line one of the revision\nLine two of the revision\nLine three of the revision\nLine four of the revision" }),
        );
        assert!(!ok, "{out}");
        assert!(out.contains("approval cards"), "{out}");
        let after = recipes::artifact(&conn, &run_id, "StanzaMap").unwrap();
        assert_eq!(before, after);
        let run = recipes::get_run(&conn, &run_id).unwrap();
        assert_eq!(run.status, "waiting_approval");
    }

    #[test]
    fn approval_card_still_applies_while_the_run_waits() {
        let (conn, dir, _conv, run_id) = waiting_run();
        let applied = apply_pending(&conn, &dir, &run_id, 0, None).unwrap();
        assert!(applied.contains("Applied"));
        let map = recipes::artifact(&conn, &run_id, "StanzaMap")
            .unwrap()
            .unwrap();
        let text = map["stanzas"][0]["full_text"].as_str().unwrap();
        assert!(text.contains("A quieter opening line"));
    }

    #[test]
    fn hung_poetry_thread_recovers_the_dangling_apply_edit() {
        let (conn, dir, conv, run_id) = waiting_run();
        db::insert_message(
            &conn,
            &conv,
            "user",
            "Please help me shape a short poem.",
            None,
        )
        .unwrap();
        for i in 0..8 {
            let id = format!("scan{i}");
            db::insert_message_with(
                &conn,
                &conv,
                "assistant",
                "",
                Some("ollama::qwen4:latest"),
                db::MessageExtras {
                    tool_calls: Some(vec![db::StoredToolCall {
                        id: id.clone(),
                        name: "analyze_meter".into(),
                        arguments: json!({ "lines": ["A short synthetic line"] }),
                        parse_error: None,
                        diff: None,
                        note: None,
                    }]),
                    ..Default::default()
                },
            )
            .unwrap();
            db::insert_message_with(
                &conn,
                &conv,
                "tool",
                "The strip shows how the line sits.",
                None,
                db::MessageExtras {
                    tool_call_id: Some(id),
                    tool_name: Some("analyze_meter".into()),
                    tool_ok: Some(true),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        db::insert_message(
            &conn,
            &conv,
            "assistant",
            "[Output-limit response discarded. No pending tool calls were executed.]",
            Some("ollama::qwen4:latest"),
        )
        .unwrap();
        db::insert_message(&conn, &conv, "assistant", "", Some("ollama::qwen4:latest")).unwrap();
        db::insert_message(
            &conn,
            &conv,
            "user",
            "All four look good — go ahead and apply them, then show me the full revised poem",
            None,
        )
        .unwrap();
        db::insert_message_with(
            &conn,
            &conv,
            "assistant",
            "Applying all four approved edits to the stanza map now.",
            Some("ollama::qwen4:latest"),
            db::MessageExtras {
                tool_calls: Some(vec![db::StoredToolCall {
                    id: "apply0".into(),
                    name: "apply_edit".into(),
                    arguments: json!({
                        "index": 0,
                        "text": "Line one of the revision\nLine two of the revision\nLine three of the revision\nLine four of the revision"
                    }),
                    parse_error: None,
                    diff: None,
                    note: None,
                }]),
                ..Default::default()
            },
        )
        .unwrap();

        let recovered = db::recover_interrupted_tools(&conn, &conv).unwrap();
        assert_eq!(recovered, 1);
        assert_eq!(db::recover_interrupted_tools(&conn, &conv).unwrap(), 0);
        let messages = db::list_messages(&conn, &conv).unwrap();
        let result = messages
            .iter()
            .find(|m| m.tool_call_id.as_deref() == Some("apply0"))
            .expect("interrupted result");
        assert_eq!(result.content, db::INTERRUPTED_TOOL);
        assert_eq!(result.tool_ok, Some(false));

        let ordered = db::messages_with_tool_results_in_order(&messages);
        let call_at = ordered
            .iter()
            .position(|m| {
                m.tool_calls
                    .as_ref()
                    .is_some_and(|calls| calls.iter().any(|c| c.id == "apply0"))
            })
            .unwrap();
        assert_eq!(ordered[call_at + 1].tool_call_id.as_deref(), Some("apply0"));

        let (ok, out) = run(&conn, &dir, &conv, "apply_edit", &json!({ "index": 0 }));
        assert!(!ok, "{out}");
        assert!(out.contains("approval cards"), "{out}");
        let run = recipes::get_run(&conn, &run_id).unwrap();
        assert_eq!(run.status, "waiting_approval");
        assert_eq!(run.current_stage, "arc_shaping");
    }

    #[test]
    fn apply_all_pending_clears_waiting_edits() {
        let (conn, dir, _conv, run_id) = waiting_run();
        apply_all_pending(&conn, &dir, &run_id).unwrap();
        let pending = recipes::artifact(&conn, &run_id, "PendingEdit")
            .unwrap()
            .unwrap();
        assert_eq!(pending["edits"].as_array().unwrap().len(), 0);
        let run = recipes::get_run(&conn, &run_id).unwrap();
        assert_eq!(run.current_stage, "arc_shaping");
    }
}
