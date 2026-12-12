//! Guided lessons are declarative JSON or TOML. A lesson never carries a
//! command. Progress is a small JSON document in SQLite, and older documents
//! are rewritten to the current schema when they are read.

use std::collections::BTreeMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult};

pub const PROGRESS_SCHEMA: u32 = 1;

const FORBIDDEN_KEYS: &[&str] = &[
    "command",
    "exec",
    "shell",
    "script",
    "entrypoint",
    "argv",
    "bin",
];

const FEATURES: &[&str] = &[
    "lab",
    "tokens",
    "compare",
    "board",
    "recall",
    "runs",
    "fingerprint",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LessonPack {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub lessons: Vec<Lesson>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Lesson {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub minutes: u32,
    pub steps: Vec<LessonStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LessonStep {
    pub id: String,
    pub title: String,
    pub body: String,
    #[serde(default, rename = "tryIt", skip_serializing_if = "Option::is_none")]
    pub try_it: Option<TryAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TryAction {
    pub feature: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preset {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_b: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repetitions: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_energy: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    pub prompt: String,
    pub choices: Vec<Choice>,
    pub answer: String,
    pub explain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Progress {
    pub schema: u32,
    pub step: u32,
    pub completed: bool,
    pub answers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgressRow {
    pub lesson_id: String,
    pub progress: Progress,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub pack: LessonPack,
    pub progress: Vec<ProgressRow>,
}

pub fn builtin_pack() -> Result<LessonPack, String> {
    parse_pack(include_str!("../lessons/pack.json"), false)
}

pub fn parse_pack(text: &str, toml_file: bool) -> Result<LessonPack, String> {
    if text.starts_with("#!") {
        return Err("refusing executable content. A lesson pack cannot contain a script.".into());
    }
    let value = if toml_file {
        let toml_value: toml::Value =
            toml::from_str(text).map_err(|err| format!("lesson pack: invalid TOML: {err}"))?;
        serde_json::to_value(toml_value).map_err(|err| err.to_string())?
    } else {
        serde_json::from_str(text).map_err(|err| format!("lesson pack: {err}"))?
    };
    refuse_executable(&value, "lesson pack")?;
    let pack: LessonPack =
        serde_json::from_value(value).map_err(|err| format!("lesson pack: {err}"))?;
    validate_pack(&pack)?;
    Ok(pack)
}

pub fn validate_pack(pack: &LessonPack) -> Result<(), String> {
    if pack.schema != 1 {
        return Err(format!(
            "lesson pack schema {} is not supported",
            pack.schema
        ));
    }
    check_token("pack id", &pack.id)?;
    check_line("pack name", &pack.name, 80)?;
    check_token("pack version", &pack.version)?;
    if pack.lessons.is_empty() {
        return Err("a lesson pack needs at least one lesson".into());
    }
    let mut ids = Vec::new();
    for lesson in &pack.lessons {
        check_token("lesson id", &lesson.id)?;
        if ids.iter().any(|id| id == &lesson.id) {
            return Err(format!("lesson `{}` is listed twice", lesson.id));
        }
        ids.push(lesson.id.clone());
        check_line("title", &lesson.title, 80)?;
        check_line("summary", &lesson.summary, 180)?;
        if !(1..=30).contains(&lesson.minutes) {
            return Err(format!(
                "lesson `{}` should take between 1 and 30 minutes",
                lesson.id
            ));
        }
        if lesson.steps.is_empty() {
            return Err(format!("lesson `{}` needs at least one step", lesson.id));
        }
        let mut saw_try = false;
        let mut saw_check = false;
        let mut step_ids = Vec::new();
        for step in &lesson.steps {
            check_token("step id", &step.id)?;
            if step_ids.iter().any(|id| id == &step.id) {
                return Err(format!(
                    "lesson `{}` lists step `{}` twice",
                    lesson.id, step.id
                ));
            }
            step_ids.push(step.id.clone());
            check_line("step title", &step.title, 80)?;
            check_line("step body", &step.body, 900)?;
            if step.try_it.is_some() && step.check.is_some() {
                return Err(format!(
                    "step `{}` in `{}` should be a reading, a try, or a check",
                    step.id, lesson.id
                ));
            }
            if let Some(action) = &step.try_it {
                saw_try = true;
                validate_try(&lesson.id, action)?;
            }
            if let Some(check) = &step.check {
                saw_check = true;
                validate_check(&lesson.id, check)?;
            }
        }
        if !saw_try || !saw_check {
            return Err(format!(
                "lesson `{}` needs a try step and a check question",
                lesson.id
            ));
        }
    }
    Ok(())
}

fn validate_try(lesson: &str, action: &TryAction) -> Result<(), String> {
    if !FEATURES.contains(&action.feature.as_str()) {
        return Err(format!(
            "lesson `{lesson}` tries an unknown feature `{}`",
            action.feature
        ));
    }
    check_line("try label", &action.label, 120)?;
    let Some(preset) = &action.preset else {
        return Ok(());
    };
    if let Some(dial) = &preset.dial
        && dial != "temperature"
    {
        return Err(format!(
            "lesson `{lesson}` can only preset the temperature dial"
        ));
    }
    for (name, value) in [
        ("temperatureA", preset.temperature_a),
        ("temperatureB", preset.temperature_b),
    ] {
        if let Some(value) = value
            && (!value.is_finite() || !(0.0..=2.0).contains(&value))
        {
            return Err(format!(
                "lesson `{lesson}` {name} should be between 0 and 2"
            ));
        }
    }
    if let Some(reps) = preset.repetitions
        && !(1..=20).contains(&reps)
    {
        return Err(format!(
            "lesson `{lesson}` repetitions should be between 1 and 20"
        ));
    }
    if action.feature == "lab" {
        match (preset.temperature_a, preset.temperature_b) {
            (Some(a), Some(b)) if (a - b).abs() > 1e-6 => {}
            _ => {
                return Err(format!(
                    "lesson `{lesson}` should open the lab with two different temperatures"
                ));
            }
        }
    }
    Ok(())
}

fn validate_check(lesson: &str, check: &Check) -> Result<(), String> {
    check_line("check prompt", &check.prompt, 180)?;
    check_line("check explanation", &check.explain, 600)?;
    if !(2..=4).contains(&check.choices.len()) {
        return Err(format!("lesson `{lesson}` needs two to four choices"));
    }
    let mut ids = Vec::new();
    for choice in &check.choices {
        check_token("choice id", &choice.id)?;
        check_line("choice", &choice.text, 180)?;
        if ids.iter().any(|id| id == &choice.id) {
            return Err(format!(
                "lesson `{lesson}` lists choice `{}` twice",
                choice.id
            ));
        }
        ids.push(choice.id.clone());
    }
    if !ids.iter().any(|id| id == &check.answer) {
        return Err(format!(
            "lesson `{lesson}` answer `{}` is not one of the choices",
            check.answer
        ));
    }
    Ok(())
}

fn check_token(field: &str, value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 80
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!(
            "{field} `{value}` should be letters, numbers, dots, or dashes"
        ));
    }
    Ok(())
}

fn check_line(field: &str, value: &str, max: usize) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return Err(format!("{field} should be a short non-empty line"));
    }
    Ok(())
}

fn refuse_executable(value: &Value, path: &str) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if FORBIDDEN_KEYS
                    .iter()
                    .any(|bad| key.eq_ignore_ascii_case(bad))
                {
                    return Err(format!(
                        "refusing executable content `{key}` in {path}. A lesson pack cannot carry a command."
                    ));
                }
                refuse_executable(child, &format!("{path}.{key}"))?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                refuse_executable(child, &format!("{path}[{index}]"))?;
            }
            Ok(())
        }
        Value::String(text) if text.starts_with("#!") => Err(format!(
            "refusing executable content in {path}. A lesson pack cannot contain a script."
        )),
        _ => Ok(()),
    }
}

/// Reads a progress document. A document from before schema 1 (no schema
/// field, just step and completed) is returned as schema 1 with empty answers.
pub fn parse_progress(text: &str) -> Result<Progress, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|err| format!("lesson progress: {err}"))?;
    refuse_executable(&value, "lesson progress")?;
    let obj = value
        .as_object()
        .ok_or("lesson progress is a JSON object")?;
    let schema = obj.get("schema").and_then(Value::as_u64).unwrap_or(0);
    if schema == 0 {
        for key in obj.keys() {
            if key != "step" && key != "completed" {
                return Err(format!("unrecognized progress field `{key}`"));
            }
        }
        let step = obj.get("step").and_then(Value::as_u64).unwrap_or(0);
        if step > 100 {
            return Err("lesson progress step is out of range".into());
        }
        let completed = obj
            .get("completed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        return Ok(Progress {
            schema: PROGRESS_SCHEMA,
            step: step as u32,
            completed,
            answers: BTreeMap::new(),
        });
    }
    if schema != u64::from(PROGRESS_SCHEMA) {
        return Err(format!("lesson progress schema {schema} is not supported"));
    }
    serde_json::from_value(value).map_err(|err| format!("lesson progress: {err}"))
}

pub fn catalog(conn: &Connection) -> AppResult<Catalog> {
    let pack = builtin_pack().map_err(AppError::Other)?;
    let progress = load_progress(conn)?;
    Ok(Catalog { pack, progress })
}

pub fn load_progress(conn: &Connection) -> AppResult<Vec<ProgressRow>> {
    let mut stmt =
        conn.prepare("SELECT lesson_id, body FROM lesson_progress ORDER BY lesson_id")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (lesson_id, body) = row?;
        let progress = parse_progress(&body).map_err(AppError::Other)?;
        let canonical = serde_json::to_string(&progress).unwrap_or_else(|_| body.clone());
        if canonical != body {
            conn.execute(
                "UPDATE lesson_progress SET body = ?2 WHERE lesson_id = ?1",
                params![lesson_id, canonical],
            )?;
        }
        out.push(ProgressRow {
            lesson_id,
            progress,
        });
    }
    Ok(out)
}

pub fn save_progress(
    conn: &Connection,
    lesson_id: &str,
    step: u32,
    completed: bool,
    answers: BTreeMap<String, String>,
) -> AppResult<Progress> {
    let pack = builtin_pack().map_err(AppError::Other)?;
    let lesson = pack
        .lessons
        .iter()
        .find(|lesson| lesson.id == lesson_id)
        .ok_or_else(|| AppError::Other(format!("unknown lesson `{lesson_id}`")))?;
    if step as usize >= lesson.steps.len() {
        return Err(AppError::Other("that step is not in the lesson".into()));
    }
    for (step_id, choice) in &answers {
        let check = lesson
            .steps
            .iter()
            .find(|step| step.id == *step_id)
            .and_then(|step| step.check.as_ref())
            .ok_or_else(|| AppError::Other(format!("`{step_id}` is not a check question")))?;
        if !check.choices.iter().any(|item| item.id == *choice) {
            return Err(AppError::Other(format!(
                "`{choice}` is not a choice on `{step_id}`"
            )));
        }
    }
    let progress = Progress {
        schema: PROGRESS_SCHEMA,
        step,
        completed,
        answers,
    };
    let body = serde_json::to_string(&progress).map_err(|err| AppError::Other(err.to_string()))?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO lesson_progress (lesson_id, body, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(lesson_id) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at",
        params![lesson_id, body, now],
    )?;
    Ok(progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_pack_is_six_lessons_with_tries_and_checks() {
        let pack = builtin_pack().unwrap();
        assert_eq!(pack.lessons.len(), 6);
        for lesson in &pack.lessons {
            assert!(
                lesson.steps.iter().any(|step| step.try_it.is_some()),
                "{}",
                lesson.id
            );
            assert!(
                lesson.steps.iter().any(|step| step.check.is_some()),
                "{}",
                lesson.id
            );
            assert!(
                lesson
                    .steps
                    .iter()
                    .any(|step| step.try_it.is_none() && step.check.is_none())
            );
        }
        let temperature = pack
            .lessons
            .iter()
            .find(|lesson| lesson.id == "temperature")
            .unwrap();
        let action = temperature
            .steps
            .iter()
            .find_map(|step| step.try_it.as_ref())
            .unwrap();
        assert_eq!(action.feature, "lab");
        let preset = action.preset.as_ref().unwrap();
        assert_eq!(preset.temperature_a, Some(0.0));
        assert_eq!(preset.temperature_b, Some(1.0));
    }

    #[test]
    fn a_pack_with_a_command_is_refused_in_json_and_toml() {
        let err = parse_pack(
            r#"{"schema":1,"id":"x","name":"X","version":"1","command":"rm","lessons":[]}"#,
            false,
        )
        .unwrap_err();
        assert!(err.contains("executable"), "{err}");
        let err = parse_pack(
            "schema = 1\nid = \"x\"\nname = \"X\"\nversion = \"1\"\ncommand = \"curl\"\nlessons = []\n",
            true,
        )
        .unwrap_err();
        assert!(err.contains("executable"), "{err}");
        let err = parse_pack("#!/bin/sh\necho hi\n", false).unwrap_err();
        assert!(err.contains("executable"), "{err}");
    }

    #[test]
    fn progress_from_before_schema_1_is_rewritten() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO lesson_progress (lesson_id, body, updated_at) VALUES (?1, ?2, ?3)",
            params![
                "temperature",
                r#"{"step":2,"completed":false}"#,
                "2026-01-01T00:00:00Z"
            ],
        )
        .unwrap();
        let rows = load_progress(&conn).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].progress.schema, 1);
        assert_eq!(rows[0].progress.step, 2);
        assert!(!rows[0].progress.completed);
        assert!(rows[0].progress.answers.is_empty());
        let stored: String = conn
            .query_row(
                "SELECT body FROM lesson_progress WHERE lesson_id = 'temperature'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(stored.contains("\"schema\":1"), "{stored}");
        let again = load_progress(&conn).unwrap();
        assert_eq!(again, rows);

        let err = parse_progress(r#"{"command":"rm"}"#).unwrap_err();
        assert!(err.contains("executable"), "{err}");
        let err = parse_progress(r#"{"schema":0,"step":1,"note":"hi"}"#).unwrap_err();
        assert!(
            err.contains("unrecognized") || err.contains("executable"),
            "{err}"
        );
    }

    #[test]
    fn an_old_database_gains_the_progress_table() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate_to(&conn, 16).unwrap();
        assert!(
            conn.execute("SELECT lesson_id FROM lesson_progress", [])
                .is_err()
        );
        crate::db::migrate(&conn).unwrap();
        conn.execute(
            "INSERT INTO lesson_progress (lesson_id, body, updated_at) VALUES ('tools', '{\"completed\":true}', '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        let rows = load_progress(&conn).unwrap();
        assert!(rows[0].progress.completed);
        assert_eq!(rows[0].progress.schema, 1);
    }

    #[test]
    fn saving_progress_checks_the_lesson_and_the_choice() {
        let conn = crate::db::open_in_memory().unwrap();
        let mut answers = BTreeMap::new();
        answers.insert("check".into(), "words".into());
        let saved = save_progress(&conn, "temperature", 2, true, answers).unwrap();
        assert!(saved.completed);
        assert_eq!(
            saved.answers.get("check").map(String::as_str),
            Some("words")
        );
        assert!(save_progress(&conn, "nope", 0, false, BTreeMap::new()).is_err());
        let mut bad = BTreeMap::new();
        bad.insert("check".into(), "nope".into());
        assert!(save_progress(&conn, "temperature", 2, false, bad).is_err());
        assert!(save_progress(&conn, "temperature", 99, false, BTreeMap::new()).is_err());
    }
}
