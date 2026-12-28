//! Release catalog loader, seen-version tracking, and GitHub Markdown fallback parser.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::offer::{Version, version_of};

const EMBEDDED_JSON: &str = include_str!("changelog.json");
const SEEN_FILE: &str = "seen_version.txt";

/// Category badge shown on each What's New catalog card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    New,
    Improved,
    Fixed,
}

impl ChangeKind {
    pub fn glyph(self) -> char {
        match self {
            Self::New => '\u{E734}',
            Self::Improved => '\u{E898}',
            Self::Fixed => '\u{E90F}',
        }
    }
}

/// One bullet item inside a release entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeItem {
    pub kind: ChangeKind,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub target: String,
}

/// A single version block in the What's New release catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseEntry {
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub items: Vec<ChangeItem>,
}

/// Loads all embedded release entries (newest first).
pub fn load_embedded() -> Vec<ReleaseEntry> {
    serde_json::from_str::<Vec<ReleaseEntry>>(EMBEDDED_JSON).unwrap_or_default()
}

/// Parses a GitHub Release Markdown body into structured `ChangeItem`s as a fallback.
pub fn parse_markdown_release(version: &str, date: &str, body: &str) -> ReleaseEntry {
    let mut items = Vec::new();
    let mut cur_kind = ChangeKind::New;
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() { continue; }
        if line.starts_with('#') {
            let low = line.to_ascii_lowercase();
            cur_kind = if low.contains("fix") || low.contains("bug") {
                ChangeKind::Fixed
            } else if low.contains("improv") || low.contains("chang") || low.contains("perf") {
                ChangeKind::Improved
            } else {
                ChangeKind::New
            };
            continue;
        }
        let bullet = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        let Some(rest) = bullet else { continue };
        let clean = rest.trim().replace("**", "");
        if clean.is_empty() || clean.starts_with("Full Changelog:") { continue; }
        let (title, detail) = match clean.split_once(": ").or_else(|| clean.split_once(" — ")) {
            Some((t, d)) => (t.trim().to_string(), d.trim().to_string()),
            None => (clean, String::new()),
        };
        items.push(ChangeItem { kind: cur_kind, title, detail, target: String::new() });
        if items.len() >= 20 { break; }
    }
    ReleaseEntry {
        version: version.trim_start_matches(['v', 'V']).to_string(),
        date: date.chars().take(10).collect(),
        headline: format!("Release v{}", version.trim_start_matches(['v', 'V'])),
        items,
    }
}

/// Returns releases in `(from, to]` newest-first (or the latest entry if none match).
pub fn entries_for_upgrade(all: &[ReleaseEntry], from: Option<&str>, to: &str) -> Vec<ReleaseEntry> {
    let to_v = version_of(to.trim_start_matches(['v', 'V']));
    let from_v = from.and_then(|s| version_of(s.trim_start_matches(['v', 'V'])));
    if let (Some(fv), Some(tv)) = (from_v, to_v) {
        let hit: Vec<ReleaseEntry> = all
            .iter()
            .filter(|e| version_of(&e.version).is_some_and(|v| v > fv && v <= tv))
            .cloned()
            .collect();
        if !hit.is_empty() { return hit; }
    }
    all.iter()
        .find(|e| e.version == to.trim_start_matches(['v', 'V']))
        .or_else(|| all.first())
        .cloned()
        .into_iter()
        .collect()
}

/// Decides on startup whether What's New should auto-open after an upgrade.
/// Fresh installs and identical/downgraded versions return `None`.
pub fn check_startup_upgrade(dir: &Path, current: &str, update_from: Option<&str>, show_enabled: bool) -> Option<String> {
    let cur_v: Version = version_of(current)?;
    let seen_path = dir.join(SEEN_FILE);
    let seen = fs::read_to_string(&seen_path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    let upgrade_from = match update_from.map(str::trim).filter(|s| !s.is_empty() && *s != current) {
        Some(from) => Some(from.to_string()),
        None => match seen.as_deref() {
            // Fresh install: seed silently so new users are not interrupted immediately.
            None => None,
            Some(prev) => version_of(prev).filter(|&pv| pv < cur_v).map(|_| prev.to_string()),
        },
    };
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(&seen_path, current);
    if show_enabled { upgrade_from } else { None }
}

/// Returns the version string to display if `from` is missing in the embedded catalog.
pub fn has_embedded_version(version: &str) -> bool {
    let clean = version.trim_start_matches(['v', 'V']);
    load_embedded().iter().any(|e| e.version == clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("valtro-changelog-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn embedded_catalog_is_valid_and_has_no_empty_titles() {
        let list = load_embedded();
        assert!(!list.is_empty());
        assert_eq!(list[0].version, env!("CARGO_PKG_VERSION"));
        for e in &list {
            assert!(version_of(&e.version).is_some());
            assert!(!e.items.is_empty());
            for it in &e.items {
                assert!(!it.title.trim().is_empty());
            }
        }
    }

    #[test]
    fn startup_upgrade_logic_skips_fresh_same_and_downgrade() {
        let d = tmp("startup");
        // Fresh install -> silent seed
        assert_eq!(check_startup_upgrade(&d, "1.3.6", None, true), None);
        assert_eq!(fs::read_to_string(d.join(SEEN_FILE)).unwrap(), "1.3.6");
        // Normal restart -> silent
        assert_eq!(check_startup_upgrade(&d, "1.3.6", None, true), None);
        // Newer version -> triggers once
        assert_eq!(check_startup_upgrade(&d, "1.3.7", None, true), Some("1.3.6".into()));
        assert_eq!(check_startup_upgrade(&d, "1.3.7", None, true), None);
        // Downgrade -> silent
        assert_eq!(check_startup_upgrade(&d, "1.3.5", None, true), None);
        // Explicit Finished::New { from } respects toggle
        assert_eq!(check_startup_upgrade(&d, "1.3.8", Some("1.3.5"), false), None);
        assert_eq!(check_startup_upgrade(&d, "1.3.8", Some("1.3.5"), true), Some("1.3.5".into()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn entries_for_upgrade_collects_multi_version_jump_and_parses_markdown() {
        let all = load_embedded();
        let jump = entries_for_upgrade(&all, Some("1.3.4"), "1.3.6");
        assert_eq!(jump.len(), 2);
        let md = parse_markdown_release("v1.4.0", "2027-01-02T10:00:00Z", "### Added\n- **Dark Mode**: Full glass.\n### Fixed\n- Crash on resize\n- Full Changelog: https://example.com");
        assert_eq!(md.version, "1.4.0");
        assert_eq!(md.date, "2027-01-02");
        assert_eq!(md.items.len(), 2);
        assert_eq!(md.items[0].kind, ChangeKind::New);
        assert_eq!(md.items[1].kind, ChangeKind::Fixed);
    }
}
