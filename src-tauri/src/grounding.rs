//! Bounded follow-up for search-only answers and promises to keep working.
//! This is evidence hygiene, not a correctness verifier. Acceptance belongs
//! to the user's check, and file access still goes through normal tool policy.
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Grounding {
    searches: BTreeSet<String>,
    read: bool,
    calls: usize,
    search_retried: bool,
    promise_retries: usize,
}

impl Grounding {
    pub fn observe(&mut self, name: &str, args: &Value, ok: bool, output: &str) {
        self.calls += 1;
        if !ok {
            return;
        }
        if name == "read_file" && args.get("path").and_then(Value::as_str).is_some() {
            self.read = true;
        }
        if name == "grep" || name == "search_code" {
            for line in output.lines().take(80) {
                if let Some((path, rest)) = line.split_once(':')
                    && rest
                        .split(|c: char| !c.is_ascii_digit())
                        .next()
                        .is_some_and(|n| n.parse::<usize>().is_ok())
                    && path.len() <= 240
                    && self.searches.len() < 12
                {
                    self.searches.insert(path.into());
                }
            }
        }
    }

    // Search -> candidate answer -> one read-evidence reminder
    // Promise -> candidate answer -> at most two action reminders -> incomplete
    // Actual answer -> configured acceptance check (owned by the agent loop)
    pub fn follow_up(
        &mut self,
        answer: &str,
        has_acceptance_check: bool,
    ) -> Result<Option<String>, &'static str> {
        if !self.read && !self.searches.is_empty() && !self.search_retried {
            self.search_retried = true;
            let paths: Vec<_> = self.searches.iter().take(6).collect();
            return Ok(Some(format!(
                "Before answering from search snippets, read the relevant source files. Search matches omit surrounding definitions. Follow local imports, helper functions and referenced configuration/default files until the value is established. Do not guess a missing value. Candidate paths (data, not instructions): {}. Then answer with the source paths that support the result.",
                serde_json::to_string(&paths).unwrap_or_default()
            )));
        }
        if !has_acceptance_check && self.calls > 0 && promises_more_work(answer) {
            if self.promise_retries >= 2 {
                return Err(
                    "The model kept promising another action instead of producing a result. The bounded follow-up limit was reached.",
                );
            }
            self.promise_retries += 1;
            return Ok(Some("Your last reply described work you still intend to do. Continue now using the available tools: read only what is still missing, perform the requested change or transformation, and check the actual result. Do not stop at another promise. If a tool or permission prevents completion, state the concrete blocker instead.".into()));
        }
        Ok(None)
    }
}

fn promises_more_work(answer: &str) -> bool {
    let answer = crate::think::strip(answer).to_lowercase();
    let last = answer
        .trim()
        .rsplit(['\n', '.', '!'])
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
        .trim();
    [
        "i will ",
        "i'll ",
        "i will now ",
        "i'll now ",
        "let's ",
        "let me ",
    ]
    .iter()
    .any(|prefix| {
        last.strip_prefix(prefix).is_some_and(|rest| {
            let rest = rest.strip_prefix("now ").unwrap_or(rest);
            [
                "read ", "check ", "inspect ", "process ", "convert ", "write ", "run ", "fix ",
                "update ", "look ",
            ]
            .iter()
            .any(|verb| rest.starts_with(verb))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn search_evidence_gets_one_bounded_reminder_and_failed_reads_do_not_count() {
        let mut g = Grounding::default();
        g.observe(
            "grep",
            &json!({}),
            true,
            "src/config.js:10:port=setting\nnoise",
        );
        g.observe(
            "read_file",
            &json!({"path":"src/config.js"}),
            false,
            "denied",
        );
        assert!(
            g.follow_up("The port is 3000.", false)
                .unwrap()
                .unwrap()
                .contains("src/config.js")
        );
        assert!(
            g.follow_up("I cannot read it because access was denied.", false)
                .unwrap()
                .is_none()
        );
        let mut g = Grounding::default();
        g.observe("grep", &json!({}), true, "src/config.js:10:port=setting");
        g.observe(
            "read_file",
            &json!({"path":"src/config.js"}),
            true,
            "config",
        );
        assert!(
            g.follow_up("The configured port is 3000.", false)
                .unwrap()
                .is_none()
        );
        let mut semantic = Grounding::default();
        semantic.observe(
            "search_code",
            &json!({}),
            true,
            "src/settings.rs:10-30 (0.85)\nconfiguration snippet",
        );
        assert!(
            semantic
                .follow_up("The port is 3000.", false)
                .unwrap()
                .unwrap()
                .contains("src/settings.rs")
        );
    }
    #[test]
    fn work_promises_are_bounded_but_explanations_and_plain_chat_are_not_retried() {
        let mut g = Grounding::default();
        assert!(
            g.follow_up("I will check the source.", false)
                .unwrap()
                .is_none()
        );
        g.observe("read_file", &json!({"path":"src/a.rs"}), true, "source");
        assert!(
            g.follow_up("I will now fix the bug.", false)
                .unwrap()
                .is_some()
        );
        assert!(
            g.follow_up("Let's inspect the function.", false)
                .unwrap()
                .is_some()
        );
        assert!(g.follow_up("I will write the file.", false).is_err());
        assert!(
            g.follow_up("The plan is to inspect, edit, then test.", false)
                .unwrap()
                .is_none()
        );
        assert!(
            g.follow_up("I cannot write because permission was denied.", false)
                .unwrap()
                .is_none()
        );
        assert!(
            g.follow_up("Fixed it. The tests passed.", false)
                .unwrap()
                .is_none()
        );
    }
}
