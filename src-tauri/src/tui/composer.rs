//! Editing state independent of terminal I/O. Byte offsets always lie on grapheme boundaries.
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub(super) struct Composer {
    pub text: String,
    pub cursor: usize,
    history: Vec<String>,
    history_index: Option<usize>,
    draft: String,
}
impl std::fmt::Display for Composer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.text.fmt(f)
    }
}
impl std::ops::Deref for Composer {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}
impl Composer {
    pub fn insert(&mut self, text: &str) {
        if self.text.len() + text.len() > 64_000 {
            return;
        }
        self.history_index = None;
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
        // A combining mark inserted next to another character may merge clusters.
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= self.cursor)
            .unwrap_or(self.text.len());
    }
    pub fn left(&mut self) {
        self.cursor = self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
    }
    pub fn right(&mut self) {
        if let Some(g) = self.text[self.cursor..].graphemes(true).next() {
            self.cursor += g.len();
        }
    }
    pub fn backspace(&mut self) {
        let end = self.cursor;
        self.left();
        self.text.drain(self.cursor..end);
        self.snap_cursor();
    }
    pub fn delete(&mut self) {
        let start = self.cursor;
        self.right();
        self.text.drain(start..self.cursor);
        self.cursor = start;
        self.snap_cursor();
    }
    fn snap_cursor(&mut self) {
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i >= self.cursor)
            .unwrap_or(self.text.len());
    }
    pub fn home(&mut self) {
        self.cursor = self.text[..self.cursor]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
    }
    pub fn end(&mut self) {
        self.cursor = self.text[self.cursor..]
            .find('\n')
            .map(|i| self.cursor + i)
            .unwrap_or(self.text.len());
    }
    pub fn vertical(&mut self, down: bool) {
        let start = self.text[..self.cursor]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let column = self.text[start..self.cursor].graphemes(true).count();
        let target = if down {
            self.text[self.cursor..]
                .find('\n')
                .map(|i| self.cursor + i + 1)
        } else if start > 0 {
            Some(
                self.text[..start - 1]
                    .rfind('\n')
                    .map(|i| i + 1)
                    .unwrap_or(0),
            )
        } else {
            None
        };
        if let Some(target) = target {
            let end = self.text[target..]
                .find('\n')
                .map(|i| target + i)
                .unwrap_or(self.text.len());
            self.cursor = target
                + self.text[target..end]
                    .grapheme_indices(true)
                    .nth(column)
                    .map(|(i, _)| i)
                    .unwrap_or(end - target);
        } else {
            self.history(down);
        }
    }
    pub fn word_left(&mut self) {
        while self.cursor > 0
            && self.text[..self.cursor]
                .chars()
                .last()
                .is_some_and(char::is_whitespace)
        {
            self.left();
        }
        while self.cursor > 0
            && !self.text[..self.cursor]
                .chars()
                .last()
                .is_some_and(char::is_whitespace)
        {
            self.left();
        }
    }
    pub fn word_right(&mut self) {
        while self.cursor < self.text.len()
            && !self.text[self.cursor..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            self.right();
        }
        while self.cursor < self.text.len()
            && self.text[self.cursor..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
        {
            self.right();
        }
    }
    pub fn kill_word(&mut self) {
        let end = self.cursor;
        self.word_left();
        self.text.drain(self.cursor..end);
    }
    pub fn kill_to_end(&mut self) {
        let start = self.cursor;
        self.end();
        self.text.drain(start..self.cursor);
        self.cursor = start;
    }
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.history_index = None;
    }
    pub fn commit(&mut self) {
        if !self.text.trim().is_empty()
            && !self.text.starts_with('/')
            && self.history.last() != Some(&self.text)
        {
            self.history.push(self.text.clone());
            if self.history.len() > 100 {
                self.history.remove(0);
            }
        }
        self.clear();
        self.draft.clear();
    }
    pub fn history(&mut self, forward: bool) {
        if self.history.is_empty() {
            return;
        }
        let next = match (self.history_index, forward) {
            (None, true) => return,
            (None, false) => {
                self.draft = self.text.clone();
                Some(self.history.len() - 1)
            }
            (Some(i), false) => Some(i.saturating_sub(1)),
            (Some(i), true) if i + 1 < self.history.len() => Some(i + 1),
            _ => None,
        };
        self.history_index = next;
        self.text = next
            .map(|i| self.history[i].clone())
            .unwrap_or_else(|| self.draft.clone());
        self.cursor = self.text.len();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_graphemes_and_preserves_history_draft() {
        let mut c = Composer::default();
        c.insert("a👩‍💻e\u{301}");
        c.backspace();
        assert_eq!(c.text, "a👩‍💻");
        c.left();
        c.insert("界");
        c.delete();
        assert_eq!(c.text, "a界");
        c.commit();
        c.insert("draft");
        c.history(false);
        assert_eq!(c.text, "a界");
        c.history(true);
        assert_eq!(c.text, "draft");
    }
    #[test]
    fn multiline_navigation_and_word_edits() {
        let mut c = Composer::default();
        c.insert("one two\nthree");
        c.home();
        c.vertical(false);
        assert_eq!(c.cursor, 0);
        c.word_right();
        assert_eq!(c.cursor, 4);
        c.kill_to_end();
        assert_eq!(c.text, "one \nthree");
        c.kill_word();
        assert_eq!(c.text, "\nthree");
    }
}
