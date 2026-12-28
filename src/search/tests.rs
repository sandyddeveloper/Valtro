use super::local::local_page;
use super::*;

fn app(name: &str) -> AppItem {
    AppItem { name: name.into(), id: format!("id-{name}") }
}

#[test]
fn the_closer_the_name_the_better_the_score() {
    let s = |q| score("Visual Studio Code", q);
    assert_eq!(s("visual studio code"), Some(0));
    assert!(s("vis") < s("code") && s("code") < s("vsc") && s("vsc") < s("udio"));
    assert!(s("stu co").is_some());
    assert_eq!((s("xyz"), s(""), s("  ")), (None, None, None));
    assert_eq!(s("di"), None);
}

#[test]
fn a_sum_is_answered_first_and_words_are_not() {
    let r = rank(&[app("Calculator")], &[], "6*7");
    assert_eq!((r[0].name.as_str(), &r[0].target), ("= 42", &Target::Answer("42".into())));
    assert!(rank(&[app("Calculator")], &[], "calc").iter().all(|f| !matches!(f.target, Target::Answer(_))));
}

#[test]
fn letters_beyond_english_match_too() {
    assert_eq!(score("Éditeur", "éd"), Some(10));
    assert_eq!(score("ক্যালকুলেটর", "ক্যাল"), Some(10));
}

#[test]
fn an_app_stands_before_a_file_of_the_same_name_and_the_web_is_last() {
    let files = ["D:\\a\\notes.txt".to_string(), "D:\\b\\Notepad guide.pdf".to_string()];
    let r = rank(&[app("Paint"), app("Notepad")], &files, "note");
    let kinds: Vec<&str> = r.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(kinds, ["Notepad", "Notes", "notes.txt", "Notepad guide.pdf", "Search the web for “note”"]);
    assert_eq!(r[2].detail, "D:\\a");
}

#[test]
fn files_of_one_name_dont_push_out_the_settings_page() {
    let files: Vec<String> = (0..20).map(|i| format!("D:\\{i}\\Bluetooth")).collect();
    let r = rank(&[], &files, "bluetooth");
    assert_eq!(r[0].target, Target::Page("ms-settings:bluetooth"));
    assert_eq!(r.iter().filter(|f| f.name == "Bluetooth").count(), 2);
}

#[test]
fn long_folders_keep_their_ends() {
    assert_eq!(short_folder("D:\\a"), "D:\\a");
    assert_eq!(short_folder("D:\\a\\b"), "D:\\a\\b");
    assert_eq!(short_folder("D:\\a\\b\\c\\d"), "D:\\…\\c\\d");
}

#[test]
fn settings_pages_are_found_by_what_people_call_them() {
    let first = |q: &str| rank(&[], &[], q)[0].target.clone();
    assert_eq!(first("bluetooth"), Target::Page("ms-settings:bluetooth"));
    assert_eq!(first("wifi"), Target::Page("ms-settings:network-wifi"));
    assert_eq!(first("uninstall"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(first("microphone"), Target::Page(crate::taskbar::tray::MIC_SETTINGS));
}

#[test]
fn nothing_typed_finds_nothing_and_long_lists_are_cut() {
    assert!(rank(&[app("Paint")], &[], " ").is_empty());
    let many: Vec<AppItem> = (0..40).map(|i| app(&format!("Paint {i}"))).collect();
    assert_eq!(rank(&many, &[], "paint").len(), MOST + 1);
}

#[test]
fn a_path_splits_into_name_and_folder() {
    assert_eq!(split_path("C:\\a\\b.txt"), ("b.txt", "C:\\a"));
    assert_eq!(split_path("b.txt"), ("b.txt", ""));
}

#[test]
fn tr_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Tr)[0].target.clone();
    assert_eq!(page("program kaldır"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("ekran çözünürlüğü"), Target::Page("ms-settings:display"));
    assert_eq!(page("saat dilimi"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn he_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::He)[0].target.clone();
    assert_eq!(page("הסרת תוכנה"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("רזולוציה"), Target::Page("ms-settings:display"));
    assert_eq!(page("אזור זמן"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn de_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::De)[0].target.clone();
    assert_eq!(page("programm deinstallieren"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("auflösung"), Target::Page("ms-settings:display"));
    assert_eq!(page("zeitzone"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn fr_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Fr)[0].target.clone();
    assert_eq!(page("désinstaller une application"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("résolution"), Target::Page("ms-settings:display"));
    assert_eq!(page("fuseau horaire"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn es_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Es)[0].target.clone();
    assert_eq!(page("desinstalar programa"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("resolución"), Target::Page("ms-settings:display"));
    assert_eq!(page("zona horaria"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn ptbr_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::PtBr)[0].target.clone();
    assert_eq!(page("desinstalar programa"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("resolução"), Target::Page("ms-settings:display"));
    assert_eq!(page("fuso horário"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn hi_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Hi)[0].target.clone();
    assert_eq!(page("ऐप हटाएँ"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("स्क्रीन रिज़ॉल्यूशन"), Target::Page("ms-settings:display"));
    assert_eq!(page("समय क्षेत्र"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn ja_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Ja)[0].target.clone();
    assert_eq!(page("アンインストール"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("解像度"), Target::Page("ms-settings:display"));
    assert_eq!(page("タイムゾーン"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn ko_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Ko)[0].target.clone();
    assert_eq!(page("프로그램 제거"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("해상도"), Target::Page("ms-settings:display"));
    assert_eq!(page("시간대"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn ru_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Ru)[0].target.clone();
    assert_eq!(page("удалить программу"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("разрешение экрана"), Target::Page("ms-settings:display"));
    assert_eq!(page("часовой пояс"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn vi_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::Vi)[0].target.clone();
    assert_eq!(page("gỡ ứng dụng"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("độ phân giải"), Target::Page("ms-settings:display"));
    assert_eq!(page("múi giờ"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn zhcn_phrases_open_the_expected_settings_pages() {
    let page = |q| rank_in(&[], &[], q, Lang::ZhCn)[0].target.clone();
    assert_eq!(page("卸载软件"), Target::Page("ms-settings:appsfeatures"));
    assert_eq!(page("分辨率"), Target::Page("ms-settings:display"));
    assert_eq!(page("时区"), Target::Page("ms-settings:dateandtime"));
}

#[test]
fn an_exact_app_match_stays_ahead_of_a_local_settings_alias() {
    let r = rank_in(&[app("Koyu Mod")], &[], "  KOYU MOD ", Lang::Tr);
    assert!(matches!(r[0].target, Target::App(_)));
    assert_eq!(r[1].target, Target::Page("ms-settings:colors"));
    assert_eq!(r.last().unwrap().target, Target::Web("KOYU MOD".into()));
    assert_eq!(local_page(Lang::En, "koyu mod"), None);
    assert_eq!(local_page(Lang::Tr, "koyu"), None);
    assert_eq!(local_page(Lang::Tr, "SAAT DİLİMİ"), Some("Date and time"));
    assert_eq!(local_page(Lang::Fr, "fond d'écran"), Some("Background"));
}
