//! Persistent macOS Notes & Sticky Note state in `~/Library/Application Support/Valtro/notes.json`.

use serde::{Deserialize, Serialize};

use crate::settings::data_dir;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MacNote {
    pub title: String,
    pub body: String,
    pub pinned: bool,
}

pub fn load_notes() -> Vec<MacNote> {
    let p = data_dir().join("notes.json");
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| {
            vec![
                MacNote { title: "Quick Scratchpad".into(), body: "Welcome to Valtro for macOS.".into(), pinned: true },
                MacNote { title: "Release Notes".into(), body: "v1.3.8 multi-platform build".into(), pinned: false },
            ]
        })
}

pub fn save_notes(notes: &[MacNote]) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(notes) {
        let _ = std::fs::write(dir.join("notes.json"), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_serialize_cleanly() {
        let n = vec![MacNote { title: "Test".into(), body: "Body".into(), pinned: true }];
        let s = serde_json::to_string(&n).unwrap();
        let back: Vec<MacNote> = serde_json::from_str(&s).unwrap();
        assert_eq!(n, back);
    }
}
