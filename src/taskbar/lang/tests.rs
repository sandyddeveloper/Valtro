//! Tests for keyboard layout deduplication, naming, labels, and switcher rows.

use super::*;

const US: isize = 0x0409_0409;
const DVORAK: isize = 0xF002_0409u32 as i32 as isize;

/// Live check (run with --ignored): every installed layout's keyboard
/// is named. Prints counts only.
#[test]
#[ignore]
fn live_lang_names_every_keyboard() {
    let all = installed_hkls();
    let n = all.len();
    let named = all.iter().filter(|&&hkl| keyboard_name(hkl).is_some()).count();
    // The US keyboard and a Dvorak variant are on every Windows.
    let us = keyboard_name(US).is_some();
    let dvorak = keyboard_name(DVORAK).is_some();
    println!("layouts {n} named {named} us {us} dvorak {dvorak}");
    assert!(us && dvorak);
}

#[test]
fn a_layouts_registry_id_comes_from_its_high_word() {
    assert_eq!(klid_of(0x0409_0409), Klid::Key("00000409".into()), "US");
    assert_eq!(klid_of(0x040C_0409), Klid::Key("0000040C".into()), "English typed on the French keyboard");
    assert_eq!(klid_of(0xF002_0409u32 as i32 as isize), Klid::LayoutId(0x0002), "a variant, such as Dvorak");
    assert_eq!(klid_of(0xE001_0804u32 as i32 as isize), Klid::Key("E0010804".into()), "an input method");
}

#[test]
fn each_layout_is_kept_once_in_the_order_it_first_appears() {
    assert_eq!(dedupe_hkls(vec![US, US]), [US]);
    assert_eq!(dedupe_hkls(vec![DVORAK, US, DVORAK, US]), [DVORAK, US]);
    let rows = vec![(US, "English".into()), (2, "Arabic".into()), (US, "English".into()), (2, "Other".into())];
    let all = distinct(rows, |_| panic!("one layout per language"));
    assert_eq!(all, [Layout { hkl: US, name: "English".into() }, Layout { hkl: 2, name: "Arabic".into() }]);
}

#[test]
fn us_and_dvorak_keep_their_keyboard_names_even_with_the_same_language_id() {
    let rows = vec![(US, "English".into()), (DVORAK, "English".into())];
    let all = distinct(rows, |hkl| Some(if hkl == US { "US" } else { "Dvorak" }.into()));
    assert_eq!(all, [
        Layout { hkl: US, name: "English · US".into() },
        Layout { hkl: DVORAK, name: "English · Dvorak".into() },
    ]);
}

#[test]
fn layouts_sharing_a_language_are_told_apart_by_their_keyboard() {
    // #60: two English (United States) and two Arabic (Tunisia) layouts.
    let rows = vec![(1, "English (United States)".to_string()), (2, "Arabic (Tunisia)".into()), (3, "English (United States)".into()), (4, "Arabic (Tunisia)".into())];
    let keyboard = |h: isize| Some(["US", "Arabic (101)", "French", "French"][h as usize - 1].to_string());
    let names: Vec<String> = distinct(rows, keyboard).into_iter().map(|l| l.name).collect();
    assert_eq!(names, ["English (United States) · US", "Arabic (Tunisia) · Arabic (101)", "English (United States) · French", "Arabic (Tunisia) · French"]);
}

#[test]
fn one_layout_per_language_needs_no_keyboard_lookup() {
    let one = distinct(vec![(1, "English (United States)".to_string()), (2, "Arabic (Tunisia)".into())], |_| panic!("not needed"));
    assert_eq!(one.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["English (United States)", "Arabic (Tunisia)"]);
}

#[test]
fn missing_keyboard_names_are_told_apart_by_the_high_word() {
    let rows = vec![(DVORAK, "English".into()), (US, "English".into())];
    let all = distinct(rows, |_| None);
    assert_eq!(all[0].name, "English · F002");
    assert_eq!(all[1].name, "English · 0409");
}

#[test]
fn only_names_that_still_match_get_the_high_word() {
    let rows = vec![(US, "English".into()), (0x040C_0409, "English".into()), (DVORAK, "English".into())];
    let all = distinct(rows, |hkl| Some(if hkl == 0x040C_0409 { "French" } else { "Standard" }.into()));
    assert_eq!(all[0].name, "English · Standard · 0409");
    assert_eq!(all[1].name, "English · French");
    assert_eq!(all[2].name, "English · Standard · F002");
}

#[test]
fn a_layouts_language_is_its_low_word() {
    // English (India) typed with the US keyboard.
    assert_eq!(lang_id(0x0409_4009), 0x4009);
    assert_eq!(lang_id(0x0409_0409), 0x0409);
}

#[test]
fn the_label_is_the_language_over_its_region_in_capitals() {
    assert_eq!(label("eng", "IN"), Some(LangLabel { lang: "ENG".into(), region: "IN".into() }));
    assert_eq!(label(" hin ", ""), Some(LangLabel { lang: "HIN".into(), region: String::new() }));
    assert_eq!(label("", "US"), None);
}

#[test]
fn the_menu_lists_every_layout_in_order_and_marks_the_current_one() {
    let all = [Layout { hkl: 1, name: "English (India)".into() }, Layout { hkl: 2, name: "Hindi (India)".into() }];
    assert_eq!(rows(&all, 2), vec![(1, "English (India)".to_string(), false), (2, "Hindi (India)".to_string(), true)]);
    assert!(rows(&[], 2).is_empty());
}

#[test]
fn it_shows_only_with_more_than_one_layout_to_switch_between() {
    assert!(!worth_showing(true, 0));
    assert!(!worth_showing(true, 1));
    assert!(!worth_showing(true, dedupe_hkls(vec![US, US]).len()));
    assert!(worth_showing(true, 2));
    assert!(!worth_showing(false, 3));
}

/// Reads this PC's keyboard languages; prints only a count and yes/no.
#[test]
#[ignore]
fn live_lang_reads_the_current_language() {
    let l = current();
    println!("layouts={} current_found={} has_region={}", layouts(), l.is_some(), l.is_some_and(|l| !l.region.is_empty()));
}
