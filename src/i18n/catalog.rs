//! Supported UI languages and embedded split translation catalogs.

use std::collections::HashMap;

/// A language supported by Valtro.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Lang {
    En,
    PtBr,
    ZhCn,
    Es,
    Fr,
    De,
    Hi,
    Ja,
    Ko,
    Ru,
    Vi,
    Tr,
    He,
}

macro_rules! load_split_lang {
    ($prefix:literal) => {
        concat!(
            include_str!(concat!("lang/", $prefix, "_1.txt")),
            "\n",
            include_str!(concat!("lang/", $prefix, "_2.txt")),
            "\n",
            include_str!(concat!("lang/", $prefix, "_3.txt")),
            "\n",
            include_str!(concat!("lang/", $prefix, "_4.txt")),
            "\n",
            include_str!(concat!("lang/", $prefix, "_5.txt")),
            "\n",
            include_str!(concat!("lang/", $prefix, "_6.txt")),
        )
    };
}

impl Lang {
    /// All supported languages in display order.
    pub const ALL: [Lang; 13] = [
        Lang::En, Lang::PtBr, Lang::ZhCn, Lang::Es, Lang::Fr, Lang::De, Lang::Hi,
        Lang::Ja, Lang::Ko, Lang::Ru, Lang::Vi, Lang::Tr, Lang::He,
    ];

    /// Config identifier for `general.language`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::PtBr => "pt-BR",
            Lang::ZhCn => "zh-CN",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Hi => "hi",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Ru => "ru",
            Lang::Vi => "vi",
            Lang::Tr => "tr",
            Lang::He => "he",
        }
    }

    /// Endonym shown in Settings.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::PtBr => "Português (Brasil)",
            Lang::ZhCn => "简体中文",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::Hi => "हिन्दी",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Ru => "Русский",
            Lang::Vi => "Tiếng Việt",
            Lang::Tr => "Türkçe",
            Lang::He => "עברית",
        }
    }

    /// DirectWrite locale for proper glyph selection and shaping.
    pub fn locale(self) -> &'static str {
        match self {
            Lang::En => "en-us",
            Lang::PtBr => "pt-BR",
            Lang::ZhCn => "zh-CN",
            Lang::Es => "es-ES",
            Lang::Fr => "fr-FR",
            Lang::De => "de-DE",
            Lang::Hi => "hi-IN",
            Lang::Ja => "ja-JP",
            Lang::Ko => "ko-KR",
            Lang::Ru => "ru-RU",
            Lang::Vi => "vi-VN",
            Lang::Tr => "tr-TR",
            Lang::He => "he-IL",
        }
    }

    /// Resolves a config language code case-insensitively.
    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|lang| lang.code().eq_ignore_ascii_case(code))
    }

    /// Embedded raw catalog text for this language.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Lang::En => "",
            Lang::PtBr => load_split_lang!("pt-BR"),
            Lang::ZhCn => load_split_lang!("zh-CN"),
            Lang::Es => load_split_lang!("es"),
            Lang::Fr => load_split_lang!("fr"),
            Lang::De => load_split_lang!("de"),
            Lang::Hi => load_split_lang!("hi"),
            Lang::Ja => load_split_lang!("ja"),
            Lang::Ko => load_split_lang!("ko"),
            Lang::Ru => load_split_lang!("ru"),
            Lang::Vi => load_split_lang!("vi"),
            Lang::Tr => load_split_lang!("tr"),
            Lang::He => load_split_lang!("he"),
        }
    }

    pub(crate) fn from_u8(raw: u8) -> Lang {
        Lang::ALL.get(raw as usize).copied().unwrap_or(Lang::En)
    }
}

/// Parses a `key<TAB>translation` catalog into a lookup map.
pub fn parse(text: &str) -> HashMap<&str, &str> {
    text.strip_prefix('\u{FEFF}')
        .unwrap_or(text)
        .lines()
        .filter_map(entry)
        .collect()
}

/// Extracts one `(key, translation)` pair from a catalog line.
pub(crate) fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end_matches('\r');
    if line.starts_with('#') {
        return None;
    }
    let (key, text) = line.split_once('\t')?;
    (!key.is_empty() && !text.trim().is_empty() && !text.contains('\t')).then_some((key, text))
}
