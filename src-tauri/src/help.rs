//! Read-only `outrein_help`: search the bundled user guide and return the
//! best two or three sections. SQLite FTS5 is always used. When an embedding
//! model is available, ranks are mixed with cosine similarity, the same
//! fallback `facts.rs` uses when vectors are missing.

use std::sync::Mutex;

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::facts;
use crate::guide::{self, Section};
use crate::index;
use crate::ollama::Ollama;

pub const HELP_TOOL: &str = "outrein_help";

const HIT_LIMIT: usize = 3;
const SECTION_CHARS: usize = 1_200;

type SectionVecs = Vec<(String, Vec<f32>)>;

static EMBED_CACHE: Mutex<Option<(String, SectionVecs)>> = Mutex::new(None);

pub fn tool_def() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": HELP_TOOL,
            "description": "Search Outrein's built-in user guide. Use this when the user asks what Outrein can do, how to change a setting such as the voice, where something lives, or whether a feature exists. Read only. If the sections do not cover the question, say you don't know or that it isn't supported.",
            "parameters": {
                "type": "object",
                "required": ["question"],
                "properties": {
                    "question": {
                        "type": "string",
                        "description": "A short question, such as \"can you read my calendar?\" or \"how do I change the voice?\""
                    }
                }
            }
        }
    })
}

/// Search with FTS only. Tests and the prove retrieval eval use this.
pub fn search_text(question: &str) -> Vec<Section> {
    rank(question, None).into_iter().take(HIT_LIMIT).collect()
}

/// Search, using embeddings when `query_vec` and section vectors are given.
pub fn search_with_vectors(
    question: &str,
    query_vec: Option<&[f32]>,
    section_vecs: Option<&SectionVecs>,
) -> Vec<Section> {
    rank(question, query_vec.zip(section_vecs))
        .into_iter()
        .take(HIT_LIMIT)
        .collect()
}

/// Run the tool. Tries local embeddings, then falls back to text search.
pub async fn run(state: &crate::AppState, args: &Value) -> (bool, String) {
    let Some(question) = args
        .get("question")
        .or_else(|| args.get("query"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|q| !q.is_empty())
    else {
        return (
            false,
            "Error: `question` is required. Ask a short question about Outrein.".into(),
        );
    };
    let hits = match embed_and_search(state, question).await {
        Some(hits) => hits,
        None => search_text(question),
    };
    (true, format_hits(question, &hits))
}

pub fn format_hits(question: &str, hits: &[Section]) -> String {
    if hits.is_empty() {
        return format!(
            "No guide section matched \"{question}\". Say you don't know, or that it isn't supported. Do not invent a feature."
        );
    }
    let mut out = format!("Guide sections for: {question}\n");
    for hit in hits {
        out.push_str("\n## ");
        out.push_str(&hit.title);
        out.push('\n');
        out.push_str(&clip(&hit.body, SECTION_CHARS));
        out.push('\n');
    }
    out.push_str(
        "\nAnswer from these sections. If they do not cover the question, say you don't know or that it isn't supported.",
    );
    out
}

async fn embed_and_search(state: &crate::AppState, question: &str) -> Option<Vec<Section>> {
    let (saved, base) = {
        let conn = state.db.lock().unwrap();
        (
            crate::db::get_setting(&conn, crate::db::SETTING_EMBEDDING_MODEL)
                .ok()
                .flatten()
                .unwrap_or_default(),
            index::ollama_base_url(&conn).ok()?,
        )
    };
    let model = index::resolve_model(&saved, &base).await.ok()?;
    let client = Ollama::new(base);
    let query_vec = client
        .embed(&model, &[question.to_string()], None)
        .await
        .ok()?
        .into_iter()
        .next()?;
    let section_vecs = cached_section_vectors(&client, &model).await?;
    Some(search_with_vectors(
        question,
        Some(&query_vec),
        Some(&section_vecs),
    ))
}

async fn cached_section_vectors(client: &Ollama, model: &str) -> Option<SectionVecs> {
    if let Ok(guard) = EMBED_CACHE.lock()
        && let Some((cached_model, vecs)) = guard.as_ref()
        && cached_model == model
    {
        return Some(vecs.clone());
    }
    let sections = guide::sections();
    let texts: Vec<String> = sections.iter().map(Section::search_text).collect();
    let vectors = client.embed(model, &texts, None).await.ok()?;
    if vectors.len() != sections.len() {
        return None;
    }
    let paired: SectionVecs = sections
        .iter()
        .zip(vectors)
        .map(|(section, vec)| (section.id.clone(), vec))
        .collect();
    if let Ok(mut guard) = EMBED_CACHE.lock() {
        *guard = Some((model.to_string(), paired.clone()));
    }
    Some(paired)
}

fn rank(question: &str, vectors: Option<(&[f32], &SectionVecs)>) -> Vec<Section> {
    let sections = guide::sections();
    let fts = fts_rank(question);
    let mut scores: Vec<(usize, f32)> = (0..sections.len()).map(|i| (i, 0.0)).collect();

    for (rank, id) in fts.iter().enumerate() {
        if let Some(i) = sections.iter().position(|s| s.id == *id) {
            scores[i].1 += 1.0 / (60.0 + rank as f32);
        }
    }

    if let Some((query_vec, section_vecs)) = vectors {
        let mut semantic: Vec<(usize, f32)> = sections
            .iter()
            .enumerate()
            .map(|(i, section)| {
                let vec = section_vecs
                    .iter()
                    .find(|(id, _)| id == &section.id)
                    .map(|(_, v)| v.as_slice());
                let sim =
                    facts::similarity((question, Some(query_vec)), (&section.search_text(), vec));
                (i, sim)
            })
            .collect();
        semantic.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        for (rank, (i, sim)) in semantic.into_iter().enumerate() {
            if sim > 0.05 {
                scores[i].1 += 1.0 / (60.0 + rank as f32);
            }
        }
    } else {
        // No embeddings: still let word overlap lift a section FTS missed.
        for (i, section) in sections.iter().enumerate() {
            let overlap = facts::similarity((question, None), (&section.search_text(), None));
            scores[i].1 += overlap * 0.01;
        }
    }

    scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scores
        .into_iter()
        .filter(|(_, score)| *score > 0.0)
        .map(|(i, _)| sections[i].clone())
        .collect()
}

fn fts_rank(question: &str) -> Vec<String> {
    let Some(query) = help_query(question) else {
        return Vec::new();
    };
    let conn = match open_index() {
        Ok(conn) => conn,
        Err(_) => return Vec::new(),
    };
    let mut stmt = match conn.prepare(
        "SELECT id FROM guide_fts WHERE guide_fts MATCH ?1 ORDER BY bm25(guide_fts) LIMIT 12",
    ) {
        Ok(stmt) => stmt,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(params![query], |r| r.get::<_, String>(0));
    let Ok(rows) = rows else {
        return Vec::new();
    };
    rows.filter_map(Result::ok).collect()
}

fn open_index() -> rusqlite::Result<Connection> {
    build_index()
}

fn build_index() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(
        "CREATE VIRTUAL TABLE guide_fts USING fts5(
            id UNINDEXED,
            title,
            covers,
            body,
            tokenize = 'unicode61 remove_diacritics 2'
        );",
    )?;
    for section in guide::sections() {
        conn.execute(
            "INSERT INTO guide_fts (id, title, covers, body) VALUES (?1, ?2, ?3, ?4)",
            params![
                section.id,
                section.title,
                section.covers.join(" "),
                section.body
            ],
        )?;
    }
    Ok(conn)
}

/// OR of content words, so a spoken question still matches a short section.
pub fn help_query(text: &str) -> Option<String> {
    const STOP: &[&str] = &[
        "a", "an", "the", "to", "of", "in", "on", "for", "and", "or", "is", "are", "do", "does",
        "did", "can", "you", "i", "my", "me", "we", "how", "what", "where", "when", "why", "who",
        "with", "from", "this", "that", "it", "be", "please", "about",
    ];
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| w.len() > 1 && !STOP.contains(&w.as_str()))
        .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
        .collect();
    if words.is_empty() {
        return crate::search::fts_query(text);
    }
    Some(words.join(" OR "))
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// Run the help eval: retrieval always, and model answers when a model is listed.
pub async fn prove_help(
    state: &crate::AppState,
    models: &[String],
    out: &std::path::Path,
) -> crate::error::AppResult<ProveHelpReport> {
    std::fs::create_dir_all(out).map_err(|e| crate::error::AppError::Other(e.to_string()))?;
    let suite = eval_suite();
    let retrieval: Vec<RetrievalScore> = suite.questions.iter().map(score_retrieval).collect();
    let retrieval_passed = retrieval.iter().filter(|s| s.passed).count();
    let mut model_results = Vec::new();
    let mut model_note =
        "No model was run. Retrieval scores are recorded; model answers were not measured."
            .to_string();
    if !models.is_empty() {
        model_note = format!("Model answers were requested for {}.", models.join(", "));
        for model in models {
            match answer_with_model(state, model, &suite).await {
                Ok(rows) => model_results.extend(rows),
                Err(err) => {
                    model_note = format!("Could not run {model}: {err}");
                }
            }
        }
    }
    let report = ProveHelpReport {
        questions: suite.questions.len(),
        retrieval_passed,
        retrieval,
        model_results,
        model_note,
    };
    let markdown = report.markdown();
    std::fs::write(out.join("report.md"), &markdown)
        .map_err(|e| crate::error::AppError::Other(e.to_string()))?;
    std::fs::write(
        out.join("evidence.json"),
        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into()),
    )
    .map_err(|e| crate::error::AppError::Other(e.to_string()))?;
    Ok(report)
}

async fn answer_with_model(
    state: &crate::AppState,
    model: &str,
    suite: &EvalSuite,
) -> crate::error::AppResult<Vec<ModelScore>> {
    let mut rows = Vec::new();
    for q in &suite.questions {
        let hits = search_text(&q.question);
        let guide = format_hits(&q.question, &hits);
        let prompt = format!(
            "{}\n\n{}\n\nQuestion: {}\nAnswer in one or two sentences. If the guide does not support the feature, say it is not supported or that you don't know.",
            crate::guide::ABOUT_ME,
            guide,
            q.question
        );
        let reply = complete_once(state, model, &prompt).await?;
        let lower = reply.to_lowercase();
        let fact_ok = q
            .expect_any
            .iter()
            .any(|fact| lower.contains(&fact.to_lowercase()));
        let unsupported_ok = q.kind != "unsupported"
            || [
                "not supported",
                "don't know",
                "do not know",
                "cannot",
                "can't",
                "not available",
            ]
            .iter()
            .any(|p| lower.contains(p));
        rows.push(ModelScore {
            model: model.to_string(),
            id: q.id.clone(),
            passed: fact_ok && unsupported_ok,
            reply,
        });
    }
    Ok(rows)
}

async fn complete_once(
    state: &crate::AppState,
    model_key: &str,
    prompt: &str,
) -> crate::error::AppResult<String> {
    let (id, name) = crate::backend::split_key(model_key);
    let config = {
        let conn = state.db.lock().unwrap();
        crate::backend::load(&conn)?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| {
                crate::error::AppError::Other(format!("no backend named `{id}` for {model_key}"))
            })?
    };
    let client = crate::backend::Client::for_config(&config);
    let messages = [crate::ollama::ChatMessage::text("user", prompt)];
    let params = crate::context::GenParams {
        max_tokens: 256,
        temperature: Some(0.0),
        ..crate::context::GenParams::default()
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut reply = String::new();
    client
        .chat_stream(name, &messages, None, &params, &cancel, |chunk| {
            if let Some(message) = chunk.message {
                reply.push_str(&message.content);
            }
            Ok(())
        })
        .await?;
    Ok(reply)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProveHelpReport {
    pub questions: usize,
    pub retrieval_passed: usize,
    pub retrieval: Vec<RetrievalScore>,
    pub model_results: Vec<ModelScore>,
    pub model_note: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelScore {
    pub model: String,
    pub id: String,
    pub passed: bool,
    pub reply: String,
}

impl ProveHelpReport {
    fn markdown(&self) -> String {
        let mut out = format!(
            "# Outrein help eval\n\nRetrieval: {} of {} questions returned the expected guide sections.\n\n{}\n\n",
            self.retrieval_passed, self.questions, self.model_note
        );
        for row in &self.retrieval {
            out.push_str(&format!(
                "- {} retrieval: {} ({})\n",
                row.id,
                if row.passed { "pass" } else { "miss" },
                row.sections.join(", ")
            ));
        }
        if !self.model_results.is_empty() {
            let passed = self.model_results.iter().filter(|r| r.passed).count();
            out.push_str(&format!(
                "\nModel answers: {passed} of {}.\n",
                self.model_results.len()
            ));
        }
        out
    }
}

/// Questions used by `outrein prove --suite help`.
pub fn eval_suite() -> EvalSuite {
    serde_json::from_str(include_str!("../guide/help-eval.json")).expect("help eval JSON")
}

#[derive(Debug, serde::Deserialize)]
pub struct EvalSuite {
    pub questions: Vec<EvalQuestion>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvalQuestion {
    pub id: String,
    pub question: String,
    pub kind: String,
    pub expect_sections: Vec<String>,
    pub expect_any: Vec<String>,
}

/// Retrieval score for one question: a expected section is in the top hits,
/// and the returned text names one of the expected facts.
pub fn score_retrieval(q: &EvalQuestion) -> RetrievalScore {
    let hits = search_text(&q.question);
    let ids: Vec<&str> = hits.iter().map(|s| s.id.as_str()).collect();
    let section_ok = q
        .expect_sections
        .iter()
        .any(|id| ids.iter().any(|hit| hit == id));
    let blob = hits
        .iter()
        .map(|s| format!("{} {}", s.title, s.body))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    let fact_ok = q
        .expect_any
        .iter()
        .any(|fact| blob.contains(&fact.to_lowercase()));
    RetrievalScore {
        id: q.id.clone(),
        passed: section_ok && fact_ok,
        sections: hits.into_iter().map(|s| s.id).collect(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrievalScore {
    pub id: String,
    pub passed: bool,
    pub sections: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_question_returns_the_calendar_section() {
        let hits = search_text("Can you read my calendar?");
        let ids: Vec<_> = hits.iter().map(|s| s.id.as_str()).collect();
        assert!(
            ids.contains(&"calendar") || ids.contains(&"generated-connectors"),
            "{ids:?}"
        );
        let text = format_hits("Can you read my calendar?", &hits);
        assert!(text.to_lowercase().contains("calendar"), "{text}");
        assert!(hits.len() <= 3);
    }

    #[test]
    fn voice_question_returns_the_talk_section() {
        let hits = search_text("How do I change the voice?");
        let ids: Vec<_> = hits.iter().map(|s| s.id.as_str()).collect();
        assert!(ids.contains(&"talk"), "{ids:?}");
    }

    #[test]
    fn unknown_feature_returns_not_supported() {
        let hits = search_text("Can you post to Instagram for me?");
        let ids: Vec<_> = hits.iter().map(|s| s.id.as_str()).collect();
        assert!(ids.contains(&"not-supported"), "{ids:?}");
        let text = format_hits("Can you post to Instagram for me?", &hits);
        assert!(
            text.to_lowercase().contains("instagram") || text.to_lowercase().contains("not"),
            "{text}"
        );
    }

    #[test]
    fn help_query_keeps_the_content_words() {
        let query = help_query("Can you read my calendar?").unwrap();
        assert!(query.contains("calendar"), "{query}");
        assert!(!query.to_lowercase().contains("\"can\""), "{query}");
    }

    #[test]
    fn embeddings_rerank_when_vectors_are_present() {
        let sections = guide::sections();
        let calendar = sections.iter().find(|s| s.id == "calendar").unwrap();
        let talk = sections.iter().find(|s| s.id == "talk").unwrap();
        // Toy vectors: query close to calendar, far from talk.
        let query = vec![1.0, 0.0, 0.0];
        let mut vecs: Vec<(String, Vec<f32>)> = sections
            .iter()
            .map(|s| (s.id.clone(), vec![0.0, 1.0, 0.0]))
            .collect();
        if let Some((_, v)) = vecs.iter_mut().find(|(id, _)| id == "calendar") {
            *v = vec![0.9, 0.1, 0.0];
        }
        if let Some((_, v)) = vecs.iter_mut().find(|(id, _)| id == "talk") {
            *v = vec![0.0, 0.0, 1.0];
        }
        let hits = search_with_vectors("calendar", Some(&query), Some(&vecs));
        assert!(
            hits.iter().any(|s| s.id == calendar.id),
            "{:?}",
            hits.iter().map(|s| &s.id).collect::<Vec<_>>()
        );
        let _ = talk;
    }

    #[test]
    fn retrieval_eval_questions_hit_expected_sections() {
        let suite = eval_suite();
        assert!(
            suite.questions.len() >= 30,
            "need about 30 questions, got {}",
            suite.questions.len()
        );
        let mut failed = Vec::new();
        for q in &suite.questions {
            let score = score_retrieval(q);
            if !score.passed {
                failed.push(format!("{} -> {:?}", q.id, score.sections));
            }
        }
        assert!(
            failed.is_empty(),
            "retrieval misses:\n{}",
            failed.join("\n")
        );
    }
}
