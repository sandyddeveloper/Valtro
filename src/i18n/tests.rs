//! Unit tests for locale mapping, parsing, and placeholder substitution.

use super::*;

#[test]
fn windows_languages_map_to_the_closest_we_have() {
    assert_eq!(from_locale("en-US"), Some(Lang::En));
    assert_eq!(from_locale("en-GB"), Some(Lang::En));
    assert_eq!(from_locale("pt-PT"), Some(Lang::PtBr));
    assert_eq!(from_locale("pt-BR"), Some(Lang::PtBr));
    assert_eq!(from_locale("zh-CN"), Some(Lang::ZhCn));
    assert_eq!(from_locale("zh-SG"), Some(Lang::ZhCn));
    assert_eq!(from_locale("zh-Hans-HK"), Some(Lang::ZhCn));
    assert_eq!(from_locale("zh-TW"), None);
    assert_eq!(from_locale("zh-Hant-TW"), None);
    assert_eq!(from_locale("zh-HK"), None);
    assert_eq!(from_locale("es-MX"), Some(Lang::Es));
    assert_eq!(from_locale("fr-CA"), Some(Lang::Fr));
    assert_eq!(from_locale("de-AT"), Some(Lang::De));
    assert_eq!(from_locale("hi-IN"), Some(Lang::Hi));
    assert_eq!(from_locale("ja-JP"), Some(Lang::Ja));
    assert_eq!(from_locale("ko-KR"), Some(Lang::Ko));
    assert_eq!(from_locale("ru-RU"), Some(Lang::Ru));
    assert_eq!(from_locale("ru_UA"), Some(Lang::Ru));
    assert_eq!(from_locale("vi-VN"), Some(Lang::Vi));
    assert_eq!(from_locale("vi"), Some(Lang::Vi));
    assert_eq!(from_locale("tr-TR"), Some(Lang::Tr));
    assert_eq!(from_locale("he-IL"), Some(Lang::He));
    assert_eq!(from_locale("iw-IL"), Some(Lang::He));
    assert_eq!(from_locale("nl-NL"), None);
    assert_eq!(from_locale(""), None);
}

#[test]
fn the_setting_picks_a_language_or_follows_windows() {
    assert_eq!(resolve("system", "ja-JP"), Lang::Ja);
    assert_eq!(resolve("system", "nl-NL"), Lang::En);
    assert_eq!(resolve("system", "zh-TW"), Lang::En);
    assert_eq!(resolve("de", "ja-JP"), Lang::De);
    assert_eq!(resolve("pt-BR", "en-US"), Lang::PtBr);
    assert_eq!(resolve("pt-br", "en-US"), Lang::PtBr);
    assert_eq!(resolve("klingon", "ko-KR"), Lang::Ko);
    assert_eq!(resolve("system", "vi-VN"), Lang::Vi);
    assert_eq!(resolve("vi", "en-US"), Lang::Vi);
    assert_eq!(resolve("system", "tr-TR"), Lang::Tr);
    assert_eq!(resolve("system", "he-IL"), Lang::He);
    assert_eq!(resolve("", "fr-FR"), Lang::Fr);
}

#[test]
fn codes_round_trip_and_each_language_has_its_file() {
    for lang in Lang::ALL {
        assert_eq!(Lang::from_code(lang.code()), Some(lang));
        assert_eq!(Lang::from_u8(lang as u8), lang);
        assert!(!lang.native_name().is_empty() && !lang.locale().is_empty());
    }
    assert_eq!(Lang::from_code("system"), None);
}

#[test]
fn a_file_is_lines_of_key_tab_translation() {
    let parsed = parse(
        "\u{FEFF}# comment\r\nWi-Fi\tWLAN\r\n\nNo tab here\nVolume {}%\tLautstärke {} %\n#Off\tAus\nEmpty\t \nTwo\ttabs\there\n\tNo key\n",
    );
    assert_eq!(parsed.len(), 2, "{parsed:?}");
    assert_eq!(parsed.get("Wi-Fi"), Some(&"WLAN"));
    assert_eq!(parsed.get("Volume {}%"), Some(&"Lautstärke {} %"));
}

#[test]
fn values_fill_the_placeholders_in_order_or_by_number() {
    let args = ["3".to_string(), "Music".to_string()];
    assert_eq!(fill("{} of {}", &args), "3 of Music");
    assert_eq!(fill("{1}: {0}", &args), "Music: 3");
    assert_eq!(fill("Volume {}%", &args[..1]), "Volume 3%");
    assert_eq!(fill("no values", &args), "no values");
    assert_eq!(fill("{} {} {}", &args), "3 Music {}");
    assert_eq!(fill("{x} {", &args), "{x} {");
    assert_eq!(fill("{5}", &args), "{5}");
}

#[test]
fn placeholders_are_counted() {
    assert_eq!(placeholders("Volume {}%"), 1);
    assert_eq!(placeholders("{1} {0}"), 2);
    assert_eq!(placeholders("{x} {"), 0);
    assert_eq!(placeholders("none"), 0);
}

#[test]
fn english_is_the_key_itself() {
    assert_eq!(current(), Lang::En);
    assert_eq!(tr("Wi-Fi"), "Wi-Fi");
    assert_eq!(trf("Volume {}%", &[&40]), "Volume 40%");
}
