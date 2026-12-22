//! Encapsulated persistence and CRUD operations for `NotesPanel`.

use std::path::PathBuf;

use super::{MOST, Note, tidied};
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, tick_ms};
use crate::{kept, log};

/// What was written is kept this long after at the latest.
const SAVE_MS: u64 = 1000;

#[derive(Default)]
pub(super) struct NotesStore {
    pub notes: Vec<Note>,
    pub open: usize,
    pub file: Option<PathBuf>,
    pub dirty: bool,
    pub saved_at: u64,
    pub delete_armed: Option<u64>,
}

impl NotesStore {
    pub fn load(&mut self, file: PathBuf) -> String {
        self.notes = tidied(&kept::load::<Vec<Note>>(&file));
        self.file = Some(file);
        self.select(0)
    }

    pub fn select(&mut self, i: usize) -> String {
        if self.notes.is_empty() {
            self.notes.push(Note { text: String::new(), at_ms: now_unix_ms(), pinned: false });
        }
        self.open = i.min(self.notes.len() - 1);
        self.delete_armed = None;
        self.notes[self.open].text.clone()
    }

    pub fn update_open_text(&mut self, text: &str) {
        let Some(n) = self.notes.get_mut(self.open) else { return };
        let was_pinned = n.pinned;
        if n.text != text {
            *n = Note { text: text.to_string(), at_ms: now_unix_ms(), pinned: was_pinned };
            self.dirty = true;
        }
    }

    pub fn save(&mut self, at_once: bool) {
        if !self.dirty || (!at_once && tick_ms().saturating_sub(self.saved_at) < SAVE_MS) {
            return;
        }
        let Some(file) = &self.file else { return };
        self.saved_at = tick_ms();
        match kept::save(file, &tidied(&self.notes)) {
            Ok(()) => self.dirty = false,
            Err(e) => log::debug(&format!("keeping the notes failed: {e}")),
        }
    }

    pub fn is_full(&self) -> bool {
        self.notes.iter().filter(|n| !n.is_blank()).count() >= MOST
    }

    pub fn new_note(&mut self) -> Option<String> {
        if self.is_full() {
            return None;
        }
        self.notes.retain(|n| !n.is_blank());
        self.notes.insert(0, Note { text: String::new(), at_ms: now_unix_ms(), pinned: false });
        Some(self.select(0))
    }

    pub fn toggle_pin_open(&mut self) {
        let idx = self.open;
        let next = self.notes.get(idx).is_some_and(|n| !n.pinned && !n.is_blank());
        for (i, n) in self.notes.iter_mut().enumerate() {
            n.pinned = next && i == idx;
        }
        self.dirty = true;
        self.save(true);
    }

    pub fn unpin_all(&mut self) {
        for n in &mut self.notes {
            if n.pinned {
                n.pinned = false;
                self.dirty = true;
            }
        }
        self.save(true);
    }

    pub fn delete_open(&mut self) -> Option<String> {
        if !clear_confirmed(self.delete_armed, tick_ms()) {
            self.delete_armed = Some(tick_ms());
            return None;
        }
        self.notes.remove(self.open);
        self.dirty = true;
        let text = self.select(self.open);
        self.save(true);
        Some(text)
    }

    pub fn tidy_preserving_open(&mut self) -> String {
        let same = self.notes.get(self.open).cloned();
        self.notes = tidied(&self.notes);
        let open = same.and_then(|s| self.notes.iter().position(|n| *n == s)).unwrap_or(0);
        self.select(open)
    }

    pub fn refresh_delete_arm(&mut self) {
        self.delete_armed = self.delete_armed.filter(|t| clear_confirmed(Some(*t), tick_ms()));
    }

    pub fn open_note(&self) -> Option<&Note> {
        self.notes.get(self.open).filter(|n| !n.is_blank())
    }
}
