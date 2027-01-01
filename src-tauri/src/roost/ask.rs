//! "What needs me?", typed to Pip in any chat or in Quick Ask.
//!
//! The question is noticed by its words, and Roost answers it without a model.
//! So it works with every one, costs nothing, and can't be made up. The answer
//! has counts and names only. What the work is called goes in the step's
//! result, which a model in the cloud doesn't get (recall.rs), and what is
//! asked isn't kept at all: the chat shows it live (`RoostNeeds.tsx`).

use std::sync::LazyLock;

use regex::Regex;

use super::{Stage, Work, github};

/// How the step is named in the chat's history. No model is offered it.
pub const STEP: &str = "what_needs_you";

/// More than this is for Roost itself.
const LISTED: usize = 12;
/// Someone who only hears the answer can't follow more than this.
const SPOKEN: usize = 3;

/// The whole message has to be the question, so that the same words inside a
/// longer one are answered as usual.
static ASK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^
        (?:(?:hey|hi|hello|ok|okay|so|and)\ )?(?:pip\ )?
        (?:
            (?:what|who|what\ else|who\ else|does\ any(?:thing|one|body)|is\ there\ anything(?:\ that)?|anything)
                \ needs?\ (?:me|my\ (?P<vague>attention|approval|ok|okay))
          | (?:what|who)(?:\ is|'s)\ waiting\ (?:for|on)\ me
          | (?:is\ )?(?:any|some)(?:thing|one|body)\ waiting\ (?:for|on)\ me
          | what\ are\ (?:all\ )?my\ (?:ai\ )?(?:assistants|agents)\ (?:doing|working\ on|up\ to)
        )
        (?:\ (?:right\ now|now|today|at\ the\ moment|in\ roost))?(?:\ please)?(?:\ pip)?$",
    )
    .unwrap()
});

/// Whether a message asks it. `opening` is the first message of a chat: later
/// on, "what needs my attention?" can be about what was said before.
pub fn asks(message: &str, opening: bool) -> bool {
    if message.len() > 120 {
        return false;
    }
    let text: String = message
        .to_lowercase()
        .replace('’', "'")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '\'' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ASK.captures(&text)
        .is_some_and(|c| opening || c.name("vague").is_none())
}

pub struct Answer {
    /// For the person. It names nobody's work.
    pub text: String,
    /// For the model, if the person goes on about it.
    pub note: String,
    /// What the first waits are called, for where no list is shown beside
    /// `text`. Empty when nothing of an assistant's waits.
    pub names: String,
}

fn who(w: &Work) -> String {
    match (&w.app, &w.who) {
        (Some(app), _) => app.clone(),
        (None, Some(who)) => who.name.clone(),
        (None, None) => "Pip".into(),
    }
}

fn names(work: &[&Work]) -> String {
    let mut all: Vec<String> = Vec::new();
    for w in work {
        let name = who(w);
        if !all.contains(&name) {
            all.push(name);
        }
    }
    match all.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

fn long(ms: i64) -> String {
    let some = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match ms / 60_000 {
        0 => "less than a minute".into(),
        m @ 1..60 => some(m, "minute"),
        m @ 60..1440 => some(m / 60, "hour"),
        m => some(m / 1440, "day"),
    }
}

/// A title on one line, short enough for a list.
fn title(w: &Work) -> String {
    let one = w.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let one: String = one.chars().take(80).collect();
    match &w.project_name {
        Some(p) => format!("“{one}” in {p}"),
        None => format!("“{one}”"),
    }
}

/// Answers from `work`. `here` is the chat it was asked in, which is at work
/// only because of this question.
pub fn answer(work: &[Work], here: Option<&str>, now: i64) -> Answer {
    let (pulls, work): (Vec<&Work>, Vec<&Work>) = work
        .iter()
        .filter(|w| here.is_none() || w.chat_id.as_deref() != here)
        .partition(|w| w.source == github::ID);
    let of = |stage: Stage| -> Vec<&Work> {
        work.iter().copied().filter(|w| w.stage == stage).collect()
    };
    let mut waits = of(Stage::Waiting);
    waits.sort_by_key(|w| w.since.unwrap_or(i64::MAX));
    let busy = of(Stage::Working);
    let pulls = pulls.iter().filter(|w| w.stage == Stage::Waiting).count();

    let mut text = Vec::new();
    match waits.len() {
        0 if pulls == 0 => text.push("Nothing needs you right now.".into()),
        0 => {}
        1 => text.push(format!("One thing needs you, from {}.", names(&waits))),
        n => text.push(format!("{n} things need you, from {}.", names(&waits))),
    }
    if let Some(since) = waits.first().and_then(|w| w.since) {
        let time = long((now - since).max(0));
        text.push(if waits.len() == 1 {
            format!("It has waited {time}.")
        } else {
            format!("The longest has waited {time}.")
        });
    }
    let too = if waits.is_empty() { "" } else { " too" };
    match pulls {
        0 => {}
        1 => text.push(format!("One pull request needs you{too}.")),
        n => text.push(format!("{n} pull requests need you{too}.")),
    }
    if !busy.is_empty() {
        let jobs = if busy.len() == 1 {
            "job is"
        } else {
            "jobs are"
        };
        text.push(format!(
            "{} {jobs} going without you, from {}.",
            busy.len(),
            names(&busy)
        ));
    }

    let mut note = vec![format!(
        "Roost answered this. Waiting for the person: {}. Pull requests that need them: {pulls}. At work: {}.",
        waits.len(),
        busy.len()
    )];
    for (list, word) in [(&waits, "waits"), (&busy, "works")] {
        for w in list.iter().take(LISTED) {
            note.push(format!("- {} {word}: {}", who(w), title(w)));
        }
    }
    let mut names: Vec<String> = waits
        .iter()
        .take(SPOKEN)
        .map(|w| format!("{} asks about {}.", who(w), title(w)))
        .collect();
    if waits.len() > SPOKEN {
        names.push(format!("And {} more.", waits.len() - SPOKEN));
    }
    Answer {
        text: text.join(" "),
        note: note.join("\n"),
        names: names.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{OUTREIN, blank};
    use super::*;

    #[test]
    fn only_the_question_itself_is_noticed() {
        for yes in [
            "What needs me?",
            "Hey Pip, what needs me right now?",
            "who’s waiting for me",
            "Is anything waiting on me?",
            "Does anything need me today?",
            "What are my assistants working on?",
        ] {
            assert!(asks(yes, false), "{yes}");
        }
        for no in [
            "What needs me to restart the server?",
            "What needs to change here?",
            "Write a poem called What needs me",
            "What is waiting for me in Lisbon?",
            "What are my assistants?",
            "",
        ] {
            assert!(!asks(no, true), "{no}");
        }
        // Later in a chat this may be about an email pasted before.
        assert!(asks("What needs my attention?", true));
        assert!(!asks("What needs my attention?", false));
    }

    fn work(id: &str, app: Option<&str>, stage: Stage, since: Option<i64>) -> Work {
        Work {
            source: app.map_or(OUTREIN.into(), str::to_lowercase),
            app: app.map(Into::into),
            detail: "SECRET question".into(),
            since,
            chat_id: app.is_none().then(|| id.to_string()),
            ..blank(id.into(), "chat".into(), format!("Title {id}"), stage)
        }
    }

    #[test]
    fn the_answer_counts_and_names_and_leaves_the_rest_out() {
        let now = 100 * 60_000;
        let all = [
            work("a", Some("Codex"), Stage::Waiting, Some(now - 9 * 60_000)),
            work("b", None, Stage::Waiting, Some(now - 60_000)),
            work("c", Some("Codex"), Stage::Waiting, None),
            work("d", Some("Robin"), Stage::Working, None),
            work("e", Some("Robin"), Stage::Finished, None),
            work("here", None, Stage::Working, None),
            Work {
                source: github::ID.into(),
                ..work("g", Some("GitHub"), Stage::Waiting, Some(1))
            },
        ];
        let said = answer(&all, Some("here"), now);
        assert_eq!(
            said.text,
            "3 things need you, from Codex and Pip. The longest has waited 9 minutes. \
             One pull request needs you too. 1 job is going without you, from Robin."
        );
        assert!(said.note.contains("- Codex waits: “Title a”"));
        assert_eq!(
            said.names,
            "Codex asks about “Title a”. Pip asks about “Title b”. Codex asks about “Title c”."
        );
        let five: Vec<Work> = (0..5)
            .map(|n| work("w", Some("Codex"), Stage::Waiting, Some(n)))
            .collect();
        assert!(answer(&five, None, now).names.ends_with("And 2 more."));
        assert!(said.note.contains("- Robin works: “Title d”"));
        // Strangers can name a pull request, and a model reads this.
        assert!(!said.note.contains("Title g") && !said.note.contains("Title here"));
        assert!(!said.note.contains("SECRET") && !said.text.contains("Title"));
    }

    #[test]
    fn a_quiet_moment_is_said_plainly() {
        assert_eq!(answer(&[], None, 0).text, "Nothing needs you right now.");
        let one = [work("a", Some("Codex"), Stage::Waiting, Some(0))];
        assert_eq!(
            answer(&one, None, 3 * 3_600_000).text,
            "One thing needs you, from Codex. It has waited 3 hours."
        );
    }
}
