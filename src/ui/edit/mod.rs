//! Pure multiline text document model supporting caret movement, word selection, and undo.

#[cfg(test)]
mod tests;

use std::ops::Range;

pub const MAX_TEXT: usize = 20_000;
const MAX_UNDO: usize = 100;

/// Encapsulates editable UTF-8 text, caret/selection range, and grouped word undo history.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    text: String,
    caret: usize,
    anchor: usize,
    before: Vec<(String, usize)>,
    in_word: bool,
}

impl Text {
    pub fn new(text: &str) -> Text {
        Text { text: text.into(), caret: text.len(), anchor: text.len(), ..Text::default() }
    }

    pub fn as_str(&self) -> &str { &self.text }
    pub fn caret(&self) -> usize { self.caret }
    pub fn selection(&self) -> Range<usize> { self.caret.min(self.anchor)..self.caret.max(self.anchor) }
    pub fn selected(&self) -> &str { &self.text[self.selection()] }

    pub fn go_to(&mut self, at: usize, select: bool) {
        self.caret = whole(&self.text, at);
        if !select {
            self.anchor = self.caret;
        }
        self.in_word = false;
    }

    pub fn select_all(&mut self) {
        self.go_to(0, false);
        self.go_to(self.text.len(), true);
    }

    pub fn type_char(&mut self, c: char) {
        let joins = self.in_word && self.selection().is_empty() && !c.is_whitespace();
        self.replace(self.selection(), c.encode_utf8(&mut [0; 4]), joins);
        self.in_word = !c.is_whitespace();
    }

    pub fn insert(&mut self, s: &str) {
        let cleaned: String = s
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
            .collect();
        if !cleaned.is_empty() {
            self.replace(self.selection(), &cleaned, false);
        }
    }

    pub fn backspace(&mut self, word: bool) {
        let from = if word { word_start(&self.text, self.caret) } else { before(&self.text, self.caret) };
        self.remove(from..self.caret);
    }

    pub fn delete(&mut self, word: bool) {
        let to = if word { word_end(&self.text, self.caret) } else { after(&self.text, self.caret) };
        self.remove(self.caret..to);
    }

    pub fn left(&mut self, word: bool, select: bool) {
        let s = self.selection();
        let to = match (s.is_empty() || select, word) {
            (false, _) => s.start,
            (_, true) => word_start(&self.text, self.caret),
            _ => before(&self.text, self.caret),
        };
        self.go_to(to, select);
    }

    pub fn right(&mut self, word: bool, select: bool) {
        let s = self.selection();
        let to = match (s.is_empty() || select, word) {
            (false, _) => s.end,
            (_, true) => word_end(&self.text, self.caret),
            _ => after(&self.text, self.caret),
        };
        self.go_to(to, select);
    }

    pub fn undo(&mut self) -> bool {
        let Some((text, caret)) = self.before.pop() else { return false };
        self.text = text;
        self.go_to(caret, false);
        true
    }

    fn remove(&mut self, fallback: Range<usize>) {
        let s = self.selection();
        let gone = if s.is_empty() { fallback } else { s };
        if !gone.is_empty() {
            self.replace(gone, "", false);
        }
    }

    fn replace(&mut self, gone: Range<usize>, with: &str, joins: bool) {
        let room = MAX_TEXT.saturating_sub(self.text.chars().count() - self.text[gone.clone()].chars().count());
        if room == 0 && !with.is_empty() {
            return;
        }
        let with: String = with.chars().take(room).collect();
        if gone.is_empty() && with.is_empty() {
            return;
        }
        if !joins {
            self.before.push((self.text.clone(), self.caret));
            if self.before.len() > MAX_UNDO {
                self.before.remove(0);
            }
        }
        self.text.replace_range(gone.clone(), &with);
        self.go_to(gone.start + with.len(), false);
    }
}

fn whole(text: &str, at: usize) -> usize {
    (0..=at.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0)
}

fn before(text: &str, at: usize) -> usize {
    text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn after(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

fn word_start(text: &str, at: usize) -> usize {
    let words = text[..at].trim_end_matches(char::is_whitespace);
    words.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8())
}

fn word_end(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    let blank = rest.len() - rest.trim_start_matches(char::is_whitespace).len();
    rest[blank..].find(char::is_whitespace).map_or(text.len(), |i| at + blank + i)
}

pub fn to_utf16(text: &str, at: usize) -> u32 {
    text[..whole(text, at)].encode_utf16().count() as u32
}

pub fn from_utf16(text: &str, at: u32) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= at {
            return i;
        }
        units += c.len_utf16() as u32;
    }
    text.len()
}
