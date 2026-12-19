//! Localization service and formatting macros for PixelPerch UI strings.

pub mod catalog;
#[cfg(test)]
mod keys;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

pub use catalog::{Lang, parse};

/// Marks a string literal for translation extraction without runtime lookup.
macro_rules! k {
    ($s:literal) => {
        $s
    };
}

/// Config value indicating that the UI should follow Windows' display language.
pub const SYSTEM: &str = "system";

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

/// Thread-safe OOP localization manager governing active language and lookups.
pub struct Localization;

impl Localization {
    /// Returns the currently active UI language.
    pub fn current() -> Lang {
        Lang::from_u8(CURRENT.load(Ordering::Relaxed))
    }

    /// Switches the active language and reports whether it changed.
    pub fn set(lang: Lang) -> bool {
        CURRENT.swap(lang as u8, Ordering::Relaxed) != lang as u8
    }

    /// Applies `general.language`, falling back to Windows' UI language when needed.
    pub fn apply(setting: &str) -> bool {
        Self::set(Self::resolve(setting, &windows_language()))
    }

    /// Returns the supported language corresponding to Windows' current locale.
    pub fn windows_lang() -> Lang {
        Self::from_locale(&windows_language()).unwrap_or(Lang::En)
    }

    /// Resolves a config setting against a Windows locale string.
    pub fn resolve(setting: &str, windows: &str) -> Lang {
        Lang::from_code(setting).unwrap_or_else(|| Self::from_locale(windows).unwrap_or(Lang::En))
    }

    /// Maps a Windows locale tag (such as `pt-PT` or `zh-Hans-CN`) to the closest `Lang`.
    pub fn from_locale(name: &str) -> Option<Lang> {
        let lower = name.trim().to_ascii_lowercase().replace('_', "-");
        let mut parts = lower.split('-');
        let lang = parts.next()?;
        let rest: Vec<&str> = parts.collect();
        Some(match lang {
            "en" => Lang::En,
            "pt" => Lang::PtBr,
            "zh" if !rest.contains(&"hans") && rest.iter().any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo")) => return None,
            "zh" => Lang::ZhCn,
            "es" => Lang::Es,
            "fr" => Lang::Fr,
            "de" => Lang::De,
            "hi" => Lang::Hi,
            "ja" => Lang::Ja,
            "ko" => Lang::Ko,
            "ru" => Lang::Ru,
            "vi" => Lang::Vi,
            "tr" => Lang::Tr,
            "he" | "iw" => Lang::He,
            _ => return None,
        })
    }

    fn table(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
        static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
        TABLES[lang as usize].get_or_init(|| parse(lang.file()))
    }

    /// Translates `key` into the active language, falling back to `key` in English.
    pub fn translate(key: &str) -> &str {
        match Self::current() {
            Lang::En => key,
            lang => Self::table(lang).get(key).copied().unwrap_or(key),
        }
    }

    /// Translates `key` and substitutes `{}` / `{N}` placeholders with `args`.
    pub fn format(key: &str, args: &[&dyn Display]) -> String {
        let values: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        fill(Self::translate(key), &values)
    }
}

fn windows_language() -> String {
    use windows::Win32::Globalization::{GetUserDefaultLocaleName, GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    unsafe {
        let len = LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0);
        if len > 1 {
            return String::from_utf16_lossy(&buf[..len as usize - 1]);
        }
        let len = GetUserDefaultLocaleName(&mut buf);
        if len > 1 {
            return String::from_utf16_lossy(&buf[..len as usize - 1]);
        }
    }
    String::new()
}

pub fn current() -> Lang { Localization::current() }
pub fn set(lang: Lang) -> bool { Localization::set(lang) }
pub fn apply(setting: &str) -> bool { Localization::apply(setting) }
pub fn windows_lang() -> Lang { Localization::windows_lang() }
pub fn resolve(setting: &str, windows: &str) -> Lang { Localization::resolve(setting, windows) }
pub fn from_locale(name: &str) -> Option<Lang> { Localization::from_locale(name) }
pub fn tr(key: &str) -> &str { Localization::translate(key) }
pub fn trf(key: &str, args: &[&dyn Display]) -> String { Localization::format(key, args) }

/// Replaces positional (`{}`) and indexed (`{0}`, `{1}`) placeholders in `template`.
pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + args.iter().map(String::len).sum::<usize>());
    let (mut next, mut rest) = (0usize, template);
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').filter(|&c| after[..c].bytes().all(|b| b.is_ascii_digit()));
        match close {
            Some(c) => {
                let idx = if c == 0 {
                    next += 1;
                    next - 1
                } else {
                    after[..c].parse().unwrap_or(usize::MAX)
                };
                match args.get(idx) {
                    Some(val) => out.push_str(val),
                    None => out.push_str(&rest[open..open + c + 2]),
                }
                rest = &after[c + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Counts `{}` and `{N}` placeholders in `text`.
pub fn placeholders(text: &str) -> usize {
    let (mut count, mut rest) = (0usize, text);
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(c) if after[..c].bytes().all(|b| b.is_ascii_digit()) => {
                count += 1;
                rest = &after[c + 1..];
            }
            _ => rest = after,
        }
    }
    count
}
