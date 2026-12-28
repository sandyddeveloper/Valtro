//! Audits source `tr("...")`, `trf("...")`, and `k!("...")` keys against split translation catalogs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::catalog::entry;
use super::{Lang, placeholders};

const KEYS: &str = concat!(
    include_str!("lang/keys_1.txt"),
    "\n",
    include_str!("lang/keys_2.txt"),
    "\n",
    include_str!("lang/keys_3.txt"),
    "\n",
    include_str!("lang/keys_4.txt"),
    "\n",
    include_str!("lang/keys_5.txt"),
    "\n",
    include_str!("lang/keys_6.txt"),
);

const CHUNK_SIZE: usize = 250;

/// Scans Rust source files and validates localization catalogs.
pub struct KeyAuditor;

impl KeyAuditor {
    /// Extracts all marked string literals from a Rust source string.
    pub fn scan(src: &str) -> Vec<String> {
        let bytes = src.as_bytes();
        let mut out = Vec::new();
        for marker in ["tr(", "trf(", "k!("] {
            let mut from = 0;
            while let Some(at) = src[from..].find(marker).map(|i| i + from) {
                from = at + marker.len();
                if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                    continue;
                }
                let rest = src[from..].trim_start();
                if let Some(lit) = rest.strip_prefix('"')
                    && let Some(parsed) = literal(lit)
                {
                    out.push(parsed);
                }
            }
        }
        out
    }

    fn code_keys() -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        Self::walk_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        found
    }

    fn walk_dir(dir: &Path, found: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for item in entries.flatten() {
            let path = item.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "i18n") {
                    Self::walk_dir(&path, found);
                }
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for key in Self::scan(&text) {
                    found.entry(key).or_insert_with(|| {
                        path.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                            .unwrap_or(&path)
                            .display()
                            .to_string()
                    });
                }
            }
        }
    }

    fn listed_keys() -> BTreeSet<&'static str> {
        KEYS.lines()
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect()
    }

    fn write_split_keys(keys: &[&String]) {
        let lang_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/i18n/lang");
        for (idx, chunk) in keys.chunks(CHUNK_SIZE).enumerate() {
            let mut body: String = chunk.iter().map(|k| format!("{k}\n")).collect();
            if body.is_empty() {
                body.push('\n');
            }
            std::fs::write(lang_dir.join(format!("keys_{}.txt", idx + 1)), body).unwrap();
        }
    }
}

fn literal(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '0' => out.push('\0'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                'u' => {
                    let hex: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                '\n' | '\r' => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

#[test]
fn the_scan_finds_marked_literals() {
    let src = r#"
        p.text(tr("Wi-Fi"), r);
        let s = trf( "Volume {}%", &[&v]);
        const O: &[(&str, &str)] = &[("a", k!("Thin line"))];
        let n = str("not this"); attr("nor this"); tr(name);
        crate::i18n::tr("Say \"hi\"\u{2026}");
        tr("Long \
            line");
    "#;
    assert_eq!(KeyAuditor::scan(src), ["Wi-Fi", "Say \"hi\"…", "Long line", "Volume {}%", "Thin line"]);
}

#[test]
fn keys_are_single_lines_without_spaces_at_the_ends() {
    for (k, file) in KeyAuditor::code_keys() {
        assert!(!k.is_empty(), "an empty key in {file}");
        assert!(!k.contains(['\n', '\r', '\t']), "{k:?} in {file}");
        assert_eq!(k.trim(), k, "{k:?} in {file}");
        assert!(!k.starts_with('#'), "{k:?} in {file}");
    }
}

#[test]
fn keys_txt_lists_every_key_in_the_code() {
    let code = KeyAuditor::code_keys();
    if std::env::var_os("NP_WRITE_KEYS").is_some() {
        let all: Vec<&String> = code.keys().collect();
        KeyAuditor::write_split_keys(&all);
        return;
    }
    let listed = KeyAuditor::listed_keys();
    let missing: Vec<String> = code.iter().filter(|(k, _)| !listed.contains(k.as_str())).map(|(k, f)| format!("{k:?} ({f})")).collect();
    let unused: Vec<&&str> = listed.iter().filter(|k| !code.contains_key(**k)).collect();
    assert!(missing.is_empty() && unused.is_empty(), "missing: {missing:#?}\nunused: {unused:#?}");
}

#[test]
fn language_files_are_well_formed() {
    let listed = KeyAuditor::listed_keys();
    let mut problems = Vec::new();
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        let mut seen = BTreeSet::new();
        for (n, line) in lang.file().strip_prefix('\u{FEFF}').unwrap_or(lang.file()).lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = format!("{}.txt line {}", lang.code(), n + 1);
            if line.matches('\t').count() != 1 {
                problems.push(format!("{at}: needs one TAB"));
                continue;
            }
            let Some((key, text)) = entry(line) else {
                problems.push(format!("{at}: empty key or translation"));
                continue;
            };
            if !listed.contains(key) {
                problems.push(format!("{at}: {key:?} not in keys"));
            }
            if placeholders(key) != placeholders(text) {
                problems.push(format!("{at}: placeholder count mismatch"));
            }
            if !seen.insert(key) {
                problems.push(format!("{at}: duplicate {key:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_key_is_translated_in_every_language() {
    let listed = KeyAuditor::listed_keys();
    let mut report = Vec::new();
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        let table = super::parse(lang.file());
        let missing: Vec<&&str> = listed.iter().filter(|k| !table.contains_key(**k)).collect();
        if !missing.is_empty() {
            report.push(format!("{}: {} of {} missing", lang.code(), missing.len(), listed.len()));
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
}
