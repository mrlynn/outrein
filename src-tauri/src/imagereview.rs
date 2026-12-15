//! The see-and-redo loop: after image_generate or image_edit, a vision model
//! looks at the image and says PASS or REDO with concrete fixes. Its verdict
//! is added to the tool result, so the agent (which may be a text-only model)
//! can try again with a better prompt, up to a retry limit per turn.

use std::sync::atomic::AtomicBool;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use crate::AppState;
use crate::db::Message;
use crate::imagegen::{self, ImageGenSettings};
use crate::ollama::ChatMessage;

/// Marks a rejected image in the tool result, so later calls can count retries.
pub const REDO_MARK: &str = "Review: REDO";
const PASS_MARK: &str = "Review: PASS";
/// Longest side of the image the reviewer sees. Small models read 768px fine.
const REVIEW_SIDE: u32 = 768;

tokio::task_local! {
    /// Turns the review on or off for one run, whatever Settings say.
    static REVIEW: bool;
}

/// Runs `fut` with image review forced on or off. The headless runner uses it.
pub async fn with_review<F: std::future::Future>(on: bool, fut: F) -> F::Output {
    REVIEW.scope(on, fut).await
}

pub fn enabled(settings: &ImageGenSettings) -> bool {
    REVIEW.try_with(|v| *v).unwrap_or(settings.review)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub pass: bool,
    /// The reviewer's fixes or comments, without the PASS/REDO word.
    pub notes: String,
}

pub fn prompt(request: &str, edit: bool) -> String {
    let what = if edit {
        "An image tool was asked to change an image like this"
    } else {
        "An image tool was asked to make this image"
    };
    format!(
        "{what}:\n\n\"{request}\"\n\nLook at the attached result. Does it match the request? \
         Check the subject, any text in the image, counts, colors, composition and obvious flaws such as warped hands or garbled letters.\n\n\
         Answer with PASS or REDO on the first line. After REDO, list at most three short, concrete changes to the prompt that would fix it. After PASS, say in one line what is good."
    )
}

/// Reads PASS or REDO from the first word that is one of them. Anything else
/// counts as PASS, so an unclear reviewer never makes the agent loop.
pub fn parse(text: &str) -> Verdict {
    let clean = crate::llmjson::strip_reasoning(text);
    let trimmed = clean.trim();
    let first = trimmed
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|w| !w.is_empty())
        .unwrap_or_default()
        .to_ascii_uppercase();
    let pass = first != "REDO";
    let notes = if first == "PASS" || first == "REDO" {
        trimmed[trimmed.to_ascii_uppercase().find(&first).unwrap_or(0) + first.len()..]
            .trim_start_matches([':', '.', ' ', '*'])
            .trim()
            .to_string()
    } else {
        trimmed.to_string()
    };
    Verdict { pass, notes }
}

/// Rejected images already redone in this turn: tool results after the turn's
/// user message that carry the REDO mark.
pub fn redos_this_turn(messages: &[Message], turn_id: &str) -> u32 {
    let start = messages
        .iter()
        .position(|m| m.id == turn_id)
        .map_or(0, |i| i + 1);
    messages[start..]
        .iter()
        .filter(|m| {
            m.role == "tool"
                && m.tool_name.as_deref().is_some_and(imagegen::is_image_tool)
                && m.content.contains(REDO_MARK)
        })
        .count() as u32
}

/// Shrinks the image for the reviewer, as PNG or JPEG base64.
fn for_review(b64: &str) -> String {
    let Ok(bytes) = STANDARD.decode(b64.trim()) else {
        return b64.to_string();
    };
    match image::load_from_memory(&bytes) {
        Ok(img) if img.width().max(img.height()) > REVIEW_SIDE => {
            let small = img.thumbnail(REVIEW_SIDE, REVIEW_SIDE).to_rgb8();
            let mut out = std::io::Cursor::new(Vec::new());
            if small.write_to(&mut out, image::ImageFormat::Jpeg).is_ok() {
                STANDARD.encode(out.into_inner())
            } else {
                b64.to_string()
            }
        }
        _ => b64.to_string(),
    }
}

pub struct Review {
    pub model_key: String,
    pub verdict: Verdict,
}

/// Asks the review model about one image.
pub async fn ask(
    state: &AppState,
    model_key: &str,
    request: &str,
    edit: bool,
    image_b64: &str,
) -> Result<Verdict, String> {
    let vision = crate::vision::detect(state, model_key)
        .await
        .map_err(|e| e.to_string())?;
    if !vision.supported {
        return Err(format!(
            "{model_key} can't read images. Pick a vision model for review in Settings → Images."
        ));
    }
    let (client, name) = state.client_for(model_key).map_err(|e| e.to_string())?;
    let mut message = ChatMessage::text("user", prompt(request, edit));
    message.images = Some(vec![for_review(image_b64)]);
    let params = crate::context::GenParams {
        temperature: Some(0.0),
        think: Some(false),
        num_predict: Some(crate::llmjson::budget(300)),
        max_tokens: crate::llmjson::budget(300),
        ..crate::context::GenParams::default()
    };
    let cancel = AtomicBool::new(false);
    let mut text = String::new();
    client
        .chat_stream(&name, &[message], None, &params, &cancel, |chunk| {
            if let Some(m) = chunk.message {
                text.push_str(&m.content);
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("the review model did not answer: {e}"))?;
    Ok(parse(&text))
}

/// The line added to the tool result for the agent to act on.
pub fn note(review: &Review, retries_left: u32, tool: &str) -> String {
    let who = crate::backend::split_key(&review.model_key).1;
    let notes = if review.verdict.notes.is_empty() {
        String::new()
    } else {
        format!("\n{}", review.verdict.notes)
    };
    if review.verdict.pass {
        return format!("\n\n{PASS_MARK} ({who} looked at the image).{notes}");
    }
    let next = if retries_left > 0 {
        format!(
            "Call {tool} again with a prompt that fixes this ({retries_left} {} left this turn).",
            if retries_left == 1 {
                "retry"
            } else {
                "retries"
            }
        )
    } else {
        "No retries are left this turn: show the user the image and say what is still off.".into()
    };
    format!("\n\n{REDO_MARK} ({who} looked at the image).{notes}\n{next}")
}

/// Reviews a finished image tool call and returns the text to append, or
/// None when review is off or does not apply. A failed review is reported
/// in the text and never fails the tool call.
pub async fn review_call(
    state: &AppState,
    conv: &str,
    turn_id: &str,
    trace_key: &str,
    tool: &str,
    args: &Value,
    image_b64: &str,
) -> Option<String> {
    if !imagegen::is_image_tool(tool) {
        return None;
    }
    let (settings, chat_model, messages) = {
        let conn = state.db.lock().unwrap();
        let settings = imagegen::load(&conn).ok()?;
        let model: Option<String> = conn
            .query_row(
                "SELECT model FROM conversations WHERE id = ?1",
                [conv],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        (settings, model, crate::db::list_messages(&conn, conv).ok()?)
    };
    if !enabled(&settings) {
        return None;
    }
    let model_key = if settings.review_model.is_empty() {
        chat_model?
    } else {
        settings.review_model.clone()
    };
    let request = args
        .get("prompt")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let started = std::time::Instant::now();
    let asked = ask(
        state,
        &model_key,
        request,
        tool == imagegen::EDIT_TOOL,
        image_b64,
    )
    .await;
    let ms = started.elapsed().as_millis() as u64;
    match asked {
        Ok(verdict) => {
            let used = redos_this_turn(&messages, turn_id);
            let review = Review {
                model_key: model_key.clone(),
                verdict,
            };
            let retries_left = settings.review_retries.saturating_sub(used);
            let title = format!(
                "Image review · {} · {}",
                if review.verdict.pass { "PASS" } else { "REDO" },
                crate::backend::split_key(&model_key).1
            );
            crate::trace::record_note(
                state,
                trace_key,
                "image_review",
                &title,
                &format!("{}\n\n({ms} ms)", review.verdict.notes),
            );
            Some(note(&review, retries_left, tool))
        }
        Err(err) => {
            crate::trace::record_note(
                state,
                trace_key,
                "image_review",
                "Image review · skipped",
                &err,
            );
            Some(format!("\n\nReview skipped: {err}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_verdict_and_its_notes() {
        let v = parse("REDO\n- the sign says OPNE, spell it OPEN\n- make the door red");
        assert!(!v.pass);
        assert!(v.notes.starts_with("- the sign says OPNE"), "{}", v.notes);
        let v = parse("**PASS**: clean lighthouse, good light.");
        assert!(v.pass);
        assert_eq!(v.notes, "clean lighthouse, good light.");
        let v = parse("<think>hmm, REDO?</think>Pass. Looks right.");
        assert!(v.pass, "thinking is ignored");
        let v = parse("I am not sure what this is.");
        assert!(v.pass, "unclear answers never cause a retry");
    }

    #[test]
    fn says_how_many_retries_are_left() {
        let review = Review {
            model_key: "ollama::gemma3:4b".into(),
            verdict: Verdict {
                pass: false,
                notes: "- the fox has five legs".into(),
            },
        };
        let text = note(&review, 1, "image_generate");
        assert!(text.contains("Review: REDO (gemma3:4b looked at the image)."));
        assert!(text.contains("five legs"));
        assert!(text.contains(
            "Call image_generate again with a prompt that fixes this (1 retry left this turn)."
        ));
        let text = note(&review, 0, "image_generate");
        assert!(text.contains("No retries are left this turn"));
    }

    #[test]
    fn counts_rejected_images_since_the_turn_began() {
        let msg = |id: &str, role: &str, tool: Option<&str>, content: &str| Message {
            id: id.into(),
            role: role.into(),
            tool_name: tool.map(Into::into),
            content: content.into(),
            ..Message::default()
        };
        let messages = vec![
            msg("u0", "user", None, "old turn"),
            msg("t0", "tool", Some("image_generate"), "Saved. Review: REDO"),
            msg("u1", "user", None, "draw a fox"),
            msg(
                "t1",
                "tool",
                Some("image_generate"),
                "Saved. Review: REDO (x)",
            ),
            msg("t2", "tool", Some("read_file"), "Review: REDO in a file"),
            msg("t3", "tool", Some("image_edit"), "Saved. Review: PASS"),
        ];
        assert_eq!(redos_this_turn(&messages, "u1"), 1);
        assert_eq!(redos_this_turn(&messages, "u0"), 2);
    }

    #[test]
    fn shrinks_big_images_for_the_reviewer() {
        let big = STANDARD.encode(crate::imagegen::tests::png(2048, 1024));
        let small = STANDARD.decode(for_review(&big)).unwrap();
        assert_eq!(crate::imagegen::dimensions(&small), Some((768, 384)));
        let tiny = STANDARD.encode(crate::imagegen::tests::png(64, 64));
        assert_eq!(for_review(&tiny), tiny);
    }
}
