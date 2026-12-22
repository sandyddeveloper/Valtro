//! Encapsulated persistence, folder/tag filtering, export, and Soft Trash CRUD for Notes.

use std::path::PathBuf;

use super::{FOLDERS, MOST, Note, NoteColor, tidied};
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, tick_ms};
use crate::config::data_dir;
use crate::{kept, log};

const SAVE_MS: u64 = 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NoteFilter {
    #[default]
    All,
    Folder(String),
    Trash,
}

#[derive(Default)]
pub(crate) struct NotesStore {
    pub notes: Vec<Note>,
    pub open: usize,
    pub file: Option<PathBuf>,
    pub dirty: bool,
    pub saved_at: u64,
    pub delete_armed: Option<u64>,
    pub filter: NoteFilter,
}

impl NotesStore {
    pub fn load(&mut self, file: PathBuf) -> String {
        self.notes = tidied(&kept::load::<Vec<Note>>(&file));
        self.file = Some(file);
        self.select(0)
    }

    fn next_id(&self) -> u64 {
        let base = (now_unix_ms() as u64).max(1);
        self.notes.iter().map(|n| n.id + 1).max().unwrap_or(base).max(base)
    }

    pub fn select(&mut self, i: usize) -> String {
        if self.notes.is_empty() {
            self.notes.push(Note { id: self.next_id(), text: String::new(), at_ms: now_unix_ms(), folder: "General".into(), ..Note::default() });
        }
        self.open = i.min(self.notes.len() - 1);
        self.delete_armed = None;
        self.notes[self.open].text.clone()
    }

    pub fn select_by_id(&mut self, id: u64) -> Option<String> {
        let i = self.notes.iter().position(|n| n.id == id)?;
        Some(self.select(i))
    }

    pub fn update_open_text(&mut self, text: &str) {
        let Some(n) = self.notes.get_mut(self.open) else { return };
        if n.text != text {
            n.text = text.to_string();
            n.at_ms = now_unix_ms();
            self.dirty = true;
        }
    }

    pub fn save(&mut self, at_once: bool) {
        if !self.dirty || (!at_once && tick_ms().saturating_sub(self.saved_at) < SAVE_MS) { return; }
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

    pub fn new_note_in(&mut self, folder: &str) -> Option<String> {
        if self.is_full() { return None; }
        self.notes.retain(|n| !n.is_blank());
        let id = self.next_id();
        self.notes.insert(0, Note {
            id,
            text: String::new(),
            at_ms: now_unix_ms(),
            folder: if folder.trim().is_empty() { "General".into() } else { folder.into() },
            ..Note::default()
        });
        if self.filter == NoteFilter::Trash { self.filter = NoteFilter::All; }
        Some(self.select(0))
    }

    pub fn new_note(&mut self) -> Option<String> {
        let folder = match &self.filter {
            NoteFilter::Folder(f) => f.clone(),
            _ => "General".into(),
        };
        self.new_note_in(&folder)
    }

    pub fn toggle_pin_open(&mut self) {
        let idx = self.open;
        let next = self.notes.get(idx).is_some_and(|n| !n.pinned && !n.is_blank() && !n.is_trashed());
        for (i, n) in self.notes.iter_mut().enumerate() { n.pinned = next && i == idx; }
        self.dirty = true;
        self.save(true);
    }

    pub fn unpin_all(&mut self) {
        for n in &mut self.notes {
            if n.pinned { n.pinned = false; self.dirty = true; }
        }
        self.save(true);
    }

    pub fn cycle_open_color(&mut self) {
        if let Some(n) = self.notes.get_mut(self.open) {
            n.color = n.color.next();
            self.dirty = true;
            self.save(true);
        }
    }

    pub fn cycle_open_folder(&mut self) {
        if let Some(n) = self.notes.get_mut(self.open) {
            let cur = FOLDERS.iter().position(|f| f.eq_ignore_ascii_case(n.folder_name())).unwrap_or(0);
            n.folder = FOLDERS[(cur + 1) % FOLDERS.len()].into();
            self.dirty = true;
            self.save(true);
        }
    }

    pub fn set_open_color(&mut self, color: NoteColor) {
        if let Some(n) = self.notes.get_mut(self.open) {
            n.color = color;
            self.dirty = true;
            self.save(true);
        }
    }

    pub fn set_open_folder(&mut self, folder: &str) {
        if let Some(n) = self.notes.get_mut(self.open) {
            n.folder = folder.into();
            self.dirty = true;
            self.save(true);
        }
    }

    /// Moves active note to Soft Trash on double-click, or deletes forever if already trashed.
    pub fn delete_open(&mut self) -> Option<String> {
        if !clear_confirmed(self.delete_armed, tick_ms()) {
            self.delete_armed = Some(tick_ms());
            return None;
        }
        if self.notes.get(self.open).is_some_and(Note::is_trashed) {
            self.notes.remove(self.open);
        } else if let Some(n) = self.notes.get_mut(self.open) {
            n.trashed_at = Some(now_unix_ms());
            n.pinned = false;
        }
        self.dirty = true;
        let next_txt = self.select_first_matching().unwrap_or_else(|| self.select(0));
        self.save(true);
        Some(next_txt)
    }

    pub fn restore_open(&mut self) -> Option<String> {
        let txt = {
            let n = self.notes.get_mut(self.open)?;
            n.trashed_at = None;
            n.text.clone()
        };
        self.dirty = true;
        self.save(true);
        Some(txt)
    }

    pub fn select_first_matching(&mut self) -> Option<String> {
        let vis = self.filtered_indices("");
        vis.first().map(|&i| self.select(i))
    }

    pub fn tidy_preserving_open(&mut self) -> String {
        let same = self.notes.get(self.open).cloned();
        self.notes = tidied(&self.notes);
        let open = same.and_then(|s| self.notes.iter().position(|n| n.id == s.id)).unwrap_or(0);
        self.select(open)
    }

    pub fn refresh_delete_arm(&mut self) {
        self.delete_armed = self.delete_armed.filter(|t| clear_confirmed(Some(*t), tick_ms()));
    }

    pub fn open_note(&self) -> Option<&Note> {
        self.notes.get(self.open).filter(|n| !n.is_blank())
    }

    pub fn filtered_indices(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_ascii_lowercase();
        self.notes.iter().enumerate().filter(|(_, n)| {
            let f_ok = match &self.filter {
                NoteFilter::All => !n.is_trashed(),
                NoteFilter::Folder(f) => !n.is_trashed() && n.folder_name().eq_ignore_ascii_case(f),
                NoteFilter::Trash => n.is_trashed(),
            };
            let q_ok = q.is_empty()
                || n.text.to_ascii_lowercase().contains(&q)
                || n.folder_name().to_ascii_lowercase().contains(&q);
            f_ok && q_ok
        }).map(|(i, _)| i).collect()
    }

    pub fn folder_counts(&self) -> Vec<(String, usize)> {
        let mut counts = vec![("All".into(), self.notes.iter().filter(|n| !n.is_blank() && !n.is_trashed()).count())];
        for f in FOLDERS {
            let c = self.notes.iter().filter(|n| !n.is_blank() && !n.is_trashed() && n.folder_name().eq_ignore_ascii_case(f)).count();
            counts.push((f.into(), c));
        }
        let tr_c = self.notes.iter().filter(|n| !n.is_blank() && n.is_trashed()).count();
        counts.push(("Trash".into(), tr_c));
        counts
    }

    /// Exports the current note cleanly as Markdown to `Downloads\Valtro\Notes`.
    pub fn export_open_md(&self) -> Option<PathBuf> {
        let n = self.open_note()?;
        let base = dirs_notes_dir();
        let _ = std::fs::create_dir_all(&base);
        let slug: String = n.title().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).take(36).collect();
        let path = base.join(format!("{}.md", if slug.trim_matches('-').is_empty() { "note" } else { slug.trim_matches('-') }));
        std::fs::write(&path, format!("# {}\n\n{}\n", n.title(), n.text)).ok()?;
        Some(path)
    }
}

fn dirs_notes_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(data_dir)
        .join("Downloads")
        .join("Valtro")
        .join("Notes")
}
