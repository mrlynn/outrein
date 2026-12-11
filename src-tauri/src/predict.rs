//! Guesses made before a probe run, and a running intuition score.
//! A guess is right when the model the person picked passed that probe.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Guess {
    pub probe_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GradedGuess {
    pub probe_id: String,
    pub model: String,
    pub correct: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Intuition {
    pub correct: u32,
    pub total: u32,
    /// None until there is at least one graded guess.
    pub score: Option<f64>,
}

pub fn grade(guesses: &[Guess], results: &[(&str, &str, bool)]) -> Vec<GradedGuess> {
    guesses
        .iter()
        .map(|guess| {
            let correct = results.iter().any(|(probe, model, passed)| {
                *probe == guess.probe_id && *model == guess.model && *passed
            });
            GradedGuess {
                probe_id: guess.probe_id.clone(),
                model: guess.model.clone(),
                correct,
            }
        })
        .collect()
}

pub fn intuition_score(correct: u32, total: u32) -> Intuition {
    Intuition {
        correct,
        total,
        score: (total > 0).then_some(f64::from(correct) / f64::from(total)),
    }
}

/// A next-word guess hits when it matches one of the model's top choices,
/// ignoring surrounding spaces and case.
pub fn token_guess_hits(guess: &str, choices: &[&str]) -> bool {
    let guess = normalize_token(guess);
    if guess.is_empty() {
        return false;
    }
    choices
        .iter()
        .any(|choice| normalize_token(choice) == guess)
}

fn normalize_token(text: &str) -> String {
    text.trim().to_ascii_lowercase()
}

pub fn record(
    conn: &Connection,
    session_id: Option<&str>,
    kind: &str,
    graded: &[GradedGuess],
) -> AppResult<Intuition> {
    let now = chrono::Utc::now().to_rfc3339();
    for guess in graded {
        conn.execute(
            "INSERT INTO predictions (id, session_id, kind, probe_id, guess, correct, detail, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                uuid::Uuid::new_v4().to_string(),
                session_id,
                kind,
                guess.probe_id,
                guess.model,
                guess.correct as i64,
                Option::<String>::None,
                now,
            ],
        )?;
    }
    running(conn, "probe")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenGuessReport {
    pub hit: bool,
    pub intuition: Intuition,
}

pub fn record_token(
    conn: &Connection,
    guess: &str,
    choices: &[&str],
) -> AppResult<TokenGuessReport> {
    let hit = token_guess_hits(guess, choices);
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO predictions (id, session_id, kind, probe_id, guess, correct, detail, created_at)
         VALUES (?1, NULL, 'token', 'next-word', ?2, ?3, ?4, ?5)",
        params![
            uuid::Uuid::new_v4().to_string(),
            guess,
            hit as i64,
            serde_json::to_string(choices).unwrap_or_else(|_| "[]".into()),
            now,
        ],
    )?;
    Ok(TokenGuessReport {
        hit,
        intuition: running(conn, "token")?,
    })
}

pub fn for_session(conn: &Connection, session_id: &str) -> AppResult<Vec<GradedGuess>> {
    let mut stmt = conn.prepare(
        "SELECT probe_id, guess, correct FROM predictions
         WHERE session_id = ?1 AND kind = 'probe' ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![session_id], |row| {
        Ok(GradedGuess {
            probe_id: row.get(0)?,
            model: row.get(1)?,
            correct: row.get::<_, i64>(2)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn running(conn: &Connection, kind: &str) -> AppResult<Intuition> {
    let (correct, total): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(correct), 0), COUNT(*) FROM predictions WHERE kind = ?1 AND correct IS NOT NULL",
        params![kind],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(intuition_score(correct as u32, total as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grades_guesses_and_a_running_score() {
        let guesses = vec![
            Guess {
                probe_id: "a".into(),
                model: "qwen".into(),
            },
            Guess {
                probe_id: "b".into(),
                model: "qwen".into(),
            },
        ];
        let results = [
            ("a", "qwen", true),
            ("a", "llama", false),
            ("b", "qwen", false),
            ("b", "llama", true),
        ];
        let graded = grade(&guesses, &results);
        assert!(graded[0].correct);
        assert!(!graded[1].correct);
        let score = intuition_score(1, 2);
        assert!((score.score.unwrap() - 0.5).abs() < 0.001);
        assert!(intuition_score(0, 0).score.is_none());
    }

    #[test]
    fn token_guess_matches_a_top_choice() {
        assert!(token_guess_hits("Sydney", &[" Sydney", " Canberra"]));
        assert!(token_guess_hits("sydney", &["Sydney"]));
        assert!(!token_guess_hits("Melbourne", &[" Sydney"]));
        assert!(!token_guess_hits("  ", &["Sydney"]));
    }

    #[test]
    fn stored_guesses_add_up_across_sessions() {
        let conn = crate::db::open_in_memory().unwrap();
        record(
            &conn,
            Some("s1"),
            "probe",
            &[
                GradedGuess {
                    probe_id: "a".into(),
                    model: "qwen".into(),
                    correct: true,
                },
                GradedGuess {
                    probe_id: "b".into(),
                    model: "llama".into(),
                    correct: false,
                },
            ],
        )
        .unwrap();
        record(
            &conn,
            Some("s2"),
            "probe",
            &[GradedGuess {
                probe_id: "a".into(),
                model: "qwen".into(),
                correct: true,
            }],
        )
        .unwrap();
        let score = running(&conn, "probe").unwrap();
        assert_eq!((score.correct, score.total), (2, 3));
        assert_eq!(for_session(&conn, "s1").unwrap().len(), 2);
        let report = record_token(&conn, "Sydney", &[" Sydney", "Melbourne"]).unwrap();
        assert!(report.hit);
        assert_eq!(report.intuition.total, 1);
        assert_eq!(running(&conn, "probe").unwrap().total, 3);
    }
}
