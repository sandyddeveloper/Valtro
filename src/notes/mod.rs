//! Advanced Notes core: folders, color accents, #tags, checklists, URL detection, and soft trash.

mod desktop_check;
mod desktop_drag;
pub mod desktop_draw;
mod desktop_editor;
pub mod desktop_modal;
mod desktop_wnd;
pub mod panel;
#[cfg(test)]
mod panel_tests;
mod sidebar;
pub mod store;

use serde::{Deserialize, Serialize};

use crate::config::Rgba;

/// The most notes there are.
pub const MOST: usize = 100;

/// Built-in folder names shown in the sidebar and Centered Desktop Folder Modal.
pub const FOLDERS: [&str; 4] = ["General", "Work", "Code", "Ideas"];

fn default_folder() -> String {
    "General".into()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoteColor {
    #[default]
    Default,
    Amber,
    Sky,
    Mint,
    Violet,
    Rose,
}

impl NoteColor {
    pub const ALL: [Self; 6] = [Self::Default, Self::Amber, Self::Sky, Self::Mint, Self::Violet, Self::Rose];

    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::Amber,
            Self::Amber => Self::Sky,
            Self::Sky => Self::Mint,
            Self::Mint => Self::Violet,
            Self::Violet => Self::Rose,
            Self::Rose => Self::Default,
        }
    }

    pub fn accent(self, fallback: Rgba) -> Rgba {
        match self {
            Self::Default => fallback,
            Self::Amber => Rgba(0xF5, 0x9E, 0x0B, 0xFF),
            Self::Sky => Rgba(0x38, 0xBD, 0xF8, 0xFF),
            Self::Mint => Rgba(0x34, 0xD3, 0x99, 0xFF),
            Self::Violet => Rgba(0xA7, 0x8B, 0xFA, 0xFF),
            Self::Rose => Rgba(0xFB, 0x71, 0x85, 0xFF),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default)]
    pub id: u64,
    pub text: String,
    /// When it was last written in (ms since 1970).
    pub at_ms: i64,
    /// Pinned onto the compact closed-pill scratchpad chip.
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_folder")]
    pub folder: String,
    #[serde(default)]
    pub color: NoteColor,
    #[serde(default)]
    pub trashed_at: Option<i64>,
}

impl Note {
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn is_trashed(&self) -> bool {
        self.trashed_at.is_some()
    }

    pub fn folder_name(&self) -> &str {
        let f = self.folder.trim();
        if f.is_empty() { "General" } else { f }
    }

    /// Its first non-empty line, stripping any leading `# ` heading marker.
    pub fn title(&self) -> &str {
        self.text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| l.trim_start_matches('#').trim())
            .filter(|l| !l.is_empty())
            .unwrap_or(crate::i18n::tr("New note"))
    }

    /// Second non-empty line for card snippet previews.
    pub fn preview(&self) -> &str {
        self.text.lines().map(str::trim).filter(|l| !l.is_empty()).nth(1).unwrap_or("")
    }

    pub fn tags(&self) -> Vec<String> {
        let mut out = Vec::new();
        for w in self.text.split_whitespace() {
            if let Some(t) = w.strip_prefix('#').map(|s| s.trim_matches([',', '.', ';', ':']))
                && !t.is_empty()
                && t.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(t))
                && out.len() < 5
            {
                out.push(t.to_ascii_lowercase());
            }
        }
        out
    }

    pub fn first_url(&self) -> Option<&str> {
        self.text.split_whitespace().find_map(|w| {
            let clean = w.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';'));
            (clean.starts_with("https://") || clean.starts_with("http://")).then_some(clean)
        })
    }

    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }

    pub fn line_count(&self) -> usize {
        self.text.lines().count().max(1)
    }

    /// Counts `(done, total)` `- [ ]` / `- [x]` checklist lines.
    pub fn checklist_counts(&self) -> (usize, usize) {
        let mut done = 0;
        let mut total = 0;
        for line in self.text.lines().map(str::trim_start) {
            if line.starts_with("- [x] ") || line.starts_with("- [X] ") {
                done += 1;
                total += 1;
            } else if line.starts_with("- [ ] ") {
                total += 1;
            }
        }
        (done, total)
    }

    /// Toggles `- [ ] ` <-> `- [x] ` on line `line_idx`, returning `true` if toggled.
    pub fn toggle_checklist_line(&mut self, line_idx: usize) -> bool {
        let mut lines: Vec<String> = self.text.split('\n').map(str::to_string).collect();
        let Some(line) = lines.get_mut(line_idx) else { return false };
        let trimmed = line.trim_start();
        let lead = line.len() - trimmed.len();
        let prefix = &line[..lead];
        if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            *line = format!("{prefix}- [x] {rest}");
        } else if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
            *line = format!("{prefix}- [ ] {rest}");
        } else {
            return false;
        }
        self.text = lines.join("\n");
        true
    }
}

/// First non-blank, non-trashed pinned note title & full text for the closed-pill chip.
pub fn pinned_info(notes: &[Note]) -> Option<(&str, &str)> {
    notes.iter().find(|n| n.pinned && !n.is_blank() && !n.is_trashed()).map(|n| (n.title(), n.text.as_str()))
}

/// Assigns stable IDs, removes blank notes, and orders active newest-first ahead of trashed notes.
pub fn tidied(notes: &[Note]) -> Vec<Note> {
    let mut out: Vec<Note> = notes.iter().filter(|n| !n.is_blank()).cloned().collect();
    let mut next_id = out.iter().map(|n| n.id).max().unwrap_or(0).max(1);
    for n in &mut out {
        if n.id == 0 {
            n.id = next_id;
            next_id += 1;
        }
        if n.folder.trim().is_empty() {
            n.folder = "General".into();
        }
    }
    out.sort_by_key(|n| (n.is_trashed(), !n.pinned, std::cmp::Reverse(n.at_ms)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str, at_ms: i64) -> Note {
        Note { text: text.into(), at_ms, folder: "General".into(), ..Note::default() }
    }

    #[test]
    fn title_tags_url_and_checklist_parse_cleanly() {
        let mut n = note("# Plan\n- [ ] Write code #dev https://example.com\n- [x] Done", 10);
        assert_eq!(n.title(), "Plan");
        assert_eq!(n.tags(), ["dev"]);
        assert_eq!(n.first_url(), Some("https://example.com"));
        assert_eq!(n.checklist_counts(), (1, 2));
        assert!(n.toggle_checklist_line(1));
        assert_eq!(n.checklist_counts(), (2, 2));
    }

    #[test]
    fn legacy_json_loads_with_defaults_and_tidies() {
        let json = r#"[{"text":"old note","at_ms":1,"pinned":false},{"text":"new note","at_ms":5,"pinned":true}]"#;
        let loaded: Vec<Note> = serde_json::from_str(json).unwrap();
        let out = tidied(&loaded);
        assert_eq!(out[0].title(), "new note");
        assert_eq!(out[0].folder_name(), "General");
        assert!(out[0].id > 0);
    }
}
