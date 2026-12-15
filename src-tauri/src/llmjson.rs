//! Getting JSON out of a local model, whatever kind of model it is.
//!
//! Small calls across the app (a project's first steps, the project chat's
//! actions, Sleep's passes) ask a model for one JSON object. Local models
//! answer that in many shapes: reasoning models think first, even when asked
//! not to (DeepSeek-R1 on Ollama ignores `think: false`), and that thinking
//! counts against the reply's token budget; others wrap the object in code
//! fences or prose, leave a trailing comma, or stop half way through.
//!
//! This module copes with all of those:
//! - [`budget`] leaves room for thinking the model does anyway;
//! - [`format_for`] asks the server for structured output (Ollama `format`,
//!   OpenAI-style `response_format`), so a model that can be constrained is;
//! - [`extract`] finds the object in any reply: thinking (closed, unclosed or
//!   with only a closing tag), fences and prose around it, small syntax slips,
//!   and a reply cut off by the token limit;
//! - [`repair_prompt`] is the one follow-up turn that asks the model to
//!   rewrite its own answer as JSON;
//! - [`list_items`] reads a numbered or bulleted list, for callers that can
//!   still use one when no JSON comes at all.

use serde_json::{Map, Value};

/// Tokens a reasoning model may spend thinking before it answers. Only used
/// if the model thinks, so a model that doesn't costs nothing extra.
pub const THINK_ALLOWANCE: u32 = 3_000;

/// The reply budget for a JSON call whose answer needs about `answer` tokens.
pub fn budget(answer: u32) -> u32 {
    answer + THINK_ALLOWANCE
}

/// What to send as the server's structured-output setting: the schema when
/// there is one, else plain JSON mode.
pub fn format_for(schema: Option<&Value>) -> Value {
    schema
        .cloned()
        .unwrap_or_else(|| Value::String("json".into()))
}

/// The follow-up turn sent once when a reply had no usable JSON.
pub fn repair_prompt(example: &str) -> String {
    format!(
        "That answer wasn't the JSON object I need. Rewrite it now as only one JSON object \
in this shape, keeping what you meant:\n{example}\n\
No thinking out loud, no prose, no code fences: start with {{ and end with }}."
    )
}

/// The answer with reasoning removed: `<think>…</think>` blocks, a reply that
/// starts mid-thought and has only the closing tag (templates that open the
/// tag themselves), and other common reasoning tags.
pub fn strip_reasoning(reply: &str) -> String {
    let mut s = reply.to_string();
    for (open, close) in [
        ("<think>", "</think>"),
        ("<thinking>", "</thinking>"),
        ("<reasoning>", "</reasoning>"),
        ("<|channel|>analysis", "<|end|>"),
    ] {
        while let Some(a) = s.find(open) {
            match s[a..].find(close) {
                Some(b) => s.replace_range(a..a + b + close.len(), ""),
                // Never closed: everything after it is thought. (`extract`
                // still looks there when the answer has no JSON.)
                None => s.truncate(a),
            }
        }
        if let Some(b) = s.rfind(close) {
            s = s[b + close.len()..].to_string();
        }
    }
    s.trim().to_string()
}

/// Finds the JSON object in a model's reply. Prefers an object that has one
/// of `keys` (so a stray `{x}` in prose or thinking doesn't win); with no
/// keys, or none has them, the first object found. Looks in the answer first, then, if the
/// answer has none, in the whole reply including its thinking.
pub fn extract(reply: &str, keys: &[&str]) -> Option<Value> {
    let answer = strip_reasoning(reply);
    find(&answer, keys).or_else(|| find(reply, keys))
}

fn find(text: &str, keys: &[&str]) -> Option<Value> {
    let text = unfence(text);
    let mut first: Option<Value> = None;
    let mut skip_to = 0;
    for (start, c) in text.char_indices() {
        if start < skip_to || (c != '{' && c != '[') {
            continue;
        }
        let Some(v) = value_at(&text[start..]) else {
            continue;
        };
        match &v {
            Value::Object(_) if keys.is_empty() || keys.iter().any(|k| v.get(*k).is_some()) => {
                return Some(v);
            }
            // A bare array, such as a list of starters with no object
            // around it: a fallback, and the objects inside it aren't
            // looked at on their own.
            Value::Array(a) if a.iter().any(|x| x.is_object() || x.is_string()) => {
                skip_to = start + balanced(&text[start..]).0.len();
            }
            Value::Array(_) => continue,
            _ => {}
        }
        if first.is_none() {
            first = Some(v);
        }
    }
    first
}

/// Removes Markdown code fence lines, keeping what's inside.
fn unfence(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("```"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Reads the object or array that starts at the top of `text`: as written,
/// then with small slips repaired, then closed off if the reply was cut short.
fn value_at(text: &str) -> Option<Value> {
    let (span, complete) = balanced(text);
    if let Ok(v) = serde_json::from_str::<Value>(span) {
        return Some(v);
    }
    let fixed = repair(span);
    if let Ok(v) = serde_json::from_str::<Value>(&fixed) {
        return Some(v);
    }
    if !complete {
        let closed = close_truncated(&fixed);
        if let Ok(v) = serde_json::from_str::<Value>(&closed) {
            return Some(v);
        }
    }
    None
}

/// The balanced `{…}` or `[…]` at the top of `text`, and whether it closed.
/// Strings are respected, so braces inside them don't count.
fn balanced(text: &str) -> (&str, bool) {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, c) in text.char_indices() {
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return (&text[..i + c.len_utf8()], true);
                }
            }
            _ => {}
        }
    }
    (text, false)
}

/// Fixes the slips small models make: curly quotes, trailing commas, `//`
/// comments, raw newlines inside strings, and Python's True/False/None.
pub fn repair(s: &str) -> String {
    let s = s
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .replace(['\u{2018}', '\u{2019}'], "'");
    let mut out = String::with_capacity(s.len());
    let mut in_str = false;
    let mut esc = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            match c {
                _ if esc => {
                    esc = false;
                    out.push(c);
                }
                '\\' => {
                    esc = true;
                    out.push(c);
                }
                '"' => {
                    in_str = false;
                    out.push(c);
                }
                '\n' => out.push_str("\\n"),
                '\r' => {}
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            ',' => {
                let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
                if !matches!(next, Some('}') | Some(']')) {
                    out.push(c);
                }
            }
            _ => {
                let rest: String = chars[i..chars.len().min(i + 5)].iter().collect();
                let prev_ok = out
                    .chars()
                    .last()
                    .is_none_or(|p| !p.is_alphanumeric() && p != '_');
                let mut swapped = false;
                if prev_ok {
                    for (from, to) in [("True", "true"), ("False", "false"), ("None", "null")] {
                        if rest.starts_with(from)
                            && chars
                                .get(i + from.len())
                                .is_none_or(|n| !n.is_alphanumeric())
                        {
                            out.push_str(to);
                            i += from.len();
                            swapped = true;
                            break;
                        }
                    }
                }
                if swapped {
                    continue;
                }
                out.push(c);
            }
        }
        i += 1;
    }
    out
}

/// Closes a reply that stopped mid-object: ends an open string, drops a
/// dangling key or comma, and closes every open array and object, so what
/// was written before the cut can still be used.
pub fn close_truncated(s: &str) -> String {
    let mut stack: Vec<char> = Vec::new();
    let mut in_str = false;
    let mut esc = false;
    // Byte offset just after the last value that ended cleanly at this depth.
    let mut out = String::from(s);
    for c in s.chars() {
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '}' | ']' => {
                stack.pop();
            }
            _ => {}
        }
    }
    if esc {
        out.pop();
    }
    if in_str {
        out.push('"');
    }
    // Drop what can't stand alone at the end: a comma, a colon with no value,
    // or a key with no colon.
    loop {
        let t = out.trim_end().to_string();
        if let Some(t2) = t.strip_suffix(',') {
            out = t2.to_string();
            continue;
        }
        if let Some(t2) = t.strip_suffix(':') {
            // Remove the key before the colon too.
            out = drop_last_string(t2);
            continue;
        }
        if stack.last() == Some(&'}') && t.ends_with('"') && ends_with_key(&t) {
            out = drop_last_string(&t);
            continue;
        }
        out = t;
        break;
    }
    while let Some(c) = stack.pop() {
        out.push(c);
    }
    out
}

/// True when the string at the end of `t` sits where a key goes (after `{` or `,`).
fn ends_with_key(t: &str) -> bool {
    let body = &t[..t.len() - 1];
    let Some(open) = last_unescaped_quote(body) else {
        return false;
    };
    let before = t[..open].trim_end();
    before.ends_with('{') || before.ends_with(',')
}

fn drop_last_string(t: &str) -> String {
    let t = t.trim_end();
    if !t.ends_with('"') {
        return t.to_string();
    }
    match last_unescaped_quote(&t[..t.len() - 1]) {
        Some(open) => t[..open].to_string(),
        None => t.to_string(),
    }
}

fn last_unescaped_quote(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = b.len();
    while i > 0 {
        i -= 1;
        if b[i] == b'"' {
            let mut slashes = 0;
            let mut j = i;
            while j > 0 && b[j - 1] == b'\\' {
                slashes += 1;
                j -= 1;
            }
            if slashes % 2 == 0 {
                return Some(i);
            }
        }
    }
    None
}

/// One item of a numbered or bulleted list in prose: an optional bold or
/// colon-separated title, and the rest of the item.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    pub body: String,
}

/// Reads top-level list items (`1.`, `1)`, `-`, `*`, `•`) from a prose
/// answer. Indented lines under an item join its body.
pub fn list_items(reply: &str) -> Vec<Item> {
    let text = strip_reasoning(reply);
    let mut items: Vec<Item> = Vec::new();
    let mut in_item = false;
    for line in text.lines() {
        let indented = line.starts_with("  ") || line.starts_with('\t');
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if !indented && let Some(rest) = list_marker(t) {
            let (title, body) = split_title(rest);
            items.push(Item { title, body });
            in_item = true;
            continue;
        }
        if indented && in_item {
            let more = list_marker(t).unwrap_or(t);
            let more = clean_md(more);
            if let Some(last) = items.last_mut()
                && !more.is_empty()
            {
                if !last.body.is_empty() {
                    last.body.push(' ');
                }
                last.body.push_str(&more);
            }
            continue;
        }
        if !indented {
            in_item = false;
        }
    }
    items.retain(|i| !i.title.is_empty() || !i.body.is_empty());
    items
}

fn list_marker(t: &str) -> Option<&str> {
    for b in ["- ", "* ", "• ", "+ "] {
        if let Some(r) = t.strip_prefix(b) {
            return Some(r.trim());
        }
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits <= 2 {
        let rest = &t[digits..];
        for sep in [". ", ") ", ": "] {
            if let Some(r) = rest.strip_prefix(sep) {
                return Some(r.trim());
            }
        }
    }
    // "Step 1: …"
    if let Some(r) = t.strip_prefix("Step ") {
        let digits = r.chars().take_while(char::is_ascii_digit).count();
        if digits > 0
            && let Some(r) = r[digits..]
                .strip_prefix(':')
                .or_else(|| r[digits..].strip_prefix('.'))
        {
            return Some(r.trim());
        }
    }
    None
}

/// "**Title**: body", "**Title** – body", "Title: body", or just body.
fn split_title(item: &str) -> (String, String) {
    if let Some(rest) = item.strip_prefix("**")
        && let Some(end) = rest.find("**")
    {
        let title = rest[..end].trim().trim_end_matches(':').trim();
        let body = rest[end + 2..]
            .trim_start_matches([':', '-', '–', '—', ' '])
            .trim();
        return (clean_md(title), clean_md(body));
    }
    if let Some((t, b)) = item.split_once(": ")
        && t.split_whitespace().count() <= 8
    {
        return (clean_md(t), clean_md(b));
    }
    (String::new(), clean_md(item))
}

fn clean_md(s: &str) -> String {
    s.replace("**", "").replace('`', "").trim().to_string()
}

/// Looks up `key`, or any of `aliases`, case-insensitively: models rename
/// fields ("steps" for "starters", "Title" for "title").
pub fn field<'a>(v: &'a Value, key: &str, aliases: &[&str]) -> Option<&'a Value> {
    let obj: &Map<String, Value> = v.as_object()?;
    if let Some(x) = obj.get(key) {
        return Some(x);
    }
    std::iter::once(key)
        .chain(aliases.iter().copied())
        .find_map(|k| {
            obj.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(k))
                .map(|(_, x)| x)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plain_and_fenced_objects() {
        assert_eq!(extract("{\"a\": 1}", &[]), Some(json!({"a": 1})));
        assert_eq!(
            extract("Sure!\n```json\n{\"a\": \"b } c\"}\n```\nDone.", &["a"]),
            Some(json!({"a": "b } c"}))
        );
    }

    #[test]
    fn thinking_in_every_shape() {
        let closed = "<think>maybe {\"a\": 0}?</think>\n{\"a\": 1}";
        assert_eq!(extract(closed, &["a"]), Some(json!({"a": 1})));
        // Template opened the tag itself: only the closing tag shows.
        let orphan = "I should give {x} here.\n</think>\n\n{\"a\": 2}";
        assert_eq!(extract(orphan, &["a"]), Some(json!({"a": 2})));
        // Cut off while still thinking, but the plan was drafted inside.
        let unclosed = "<think>Draft: {\"a\": 3}. Now let me check";
        assert_eq!(extract(unclosed, &["a"]), Some(json!({"a": 3})));
        // gpt-oss style channels.
        let channel = "<|channel|>analysis<|message|>hmm<|end|><|start|>assistant<|channel|>final<|message|>{\"a\": 4}";
        assert_eq!(extract(channel, &["a"]), Some(json!({"a": 4})));
    }

    #[test]
    fn prefers_the_object_with_wanted_keys() {
        let r = "Use {curly} braces like {\"x\": 1}. Here: {\"starters\": []}";
        assert_eq!(extract(r, &["starters"]), Some(json!({"starters": []})));
        assert_eq!(extract("{\"x\": 1}", &["starters"]), Some(json!({"x": 1})));
    }

    #[test]
    fn repairs_small_slips() {
        let r = "{\u{201c}a\u{201d}: [1, 2,], // note\n \"b\": True, \"c\": None, \"d\": \"two\nlines\",}";
        assert_eq!(
            extract(r, &["a"]),
            Some(json!({"a": [1, 2], "b": true, "c": null, "d": "two\nlines"}))
        );
        // Words that merely contain True/None are left alone.
        assert_eq!(
            extract("{\"a\": \"NoneSuch\", \"b\": \"Trueish\"}", &["a"]),
            Some(json!({"a": "NoneSuch", "b": "Trueish"}))
        );
    }

    #[test]
    fn salvages_a_reply_cut_off_by_the_token_limit() {
        let cut = "{\"status\": \"ok\", \"starters\": [{\"title\": \"One\", \"brief\": \"Do one.\"}, {\"title\": \"Tw";
        let v = extract(cut, &["starters"]).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["starters"][0]["title"], "One");
        let cut = "{\"status\": \"ok\", \"facts\": [\"a\", \"b\"], \"che";
        assert_eq!(
            extract(cut, &["status"]),
            Some(json!({"status": "ok", "facts": ["a", "b"]}))
        );
        let cut = "{\"status\": \"ok\", \"check\":";
        assert_eq!(extract(cut, &["status"]), Some(json!({"status": "ok"})));
    }

    #[test]
    fn bare_array_when_no_object() {
        assert_eq!(
            extract("[{\"title\": \"a\"}]", &["starters"]),
            Some(json!([{"title": "a"}]))
        );
    }

    #[test]
    fn reads_numbered_and_bulleted_lists() {
        let prose = "To start the project:\n\n1. **Set Up Project Structure**: \n   - Create the directory.\n   - Initialize npm.\n\n2. **Install Packages**:\n   - Install Electron.\n3. Write tests: add a check.\n\nGood luck!";
        let items = list_items(prose);
        assert_eq!(items.len(), 3, "{items:?}");
        assert_eq!(items[0].title, "Set Up Project Structure");
        assert_eq!(items[0].body, "Create the directory. Initialize npm.");
        assert_eq!(items[2].title, "Write tests");
        assert_eq!(items[2].body, "add a check.");
        let bullets = "<think>x</think>- Map the code\n- Step two";
        assert_eq!(list_items(bullets).len(), 2);
    }

    #[test]
    fn fields_by_alias_and_case() {
        let v = json!({"Steps": [1], "Title": "x"});
        assert_eq!(field(&v, "starters", &["steps"]), Some(&json!([1])));
    }
}
