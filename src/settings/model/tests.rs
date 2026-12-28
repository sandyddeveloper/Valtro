//! Tests for the Settings page model and value conversions.

use super::*;
use crate::config::{Config, PANELS};
use crate::settings::edit::{set_value, toml_string};

#[test]
fn every_row_writes_a_key_the_config_accepts() {
    let c = Config::default();
    for page in pages() {
        for r in page.rows {
            let (table, key, value) = match r.control {
                Control::Toggle { table, key, get } => (table, key, get(&c).to_string()),
                Control::Choice { table, key, get, .. } => (table, key, toml_string(get(&c))),
                Control::Slider { table, key, step, get, .. } => (table, key, slider_toml(get(&c), step)),
                _ => continue,
            };
            let text = set_value("", table, key, &value);
            let parsed = crate::config::parse(&text);
            assert!(parsed.is_ok(), "{table}.{key} = {value}: {:?}", parsed.err());
            // Until it is moved, the opacity shown is the theme's own.
            if key == "opacity" {
                assert_eq!(parsed.unwrap().active_theme().tint, c.active_theme().tint);
                continue;
            }
            assert_eq!(parsed.unwrap(), c, "{table}.{key} default must round-trip");
        }
    }
}

#[test]
fn taskbar_page_edits_the_taskbar_section() {
    let page = pages().into_iter().find(|p| p.title == "Taskbar").expect("Taskbar page");
    let keys: Vec<&str> = page
        .rows
        .iter()
        .filter_map(|r| match r.control {
            Control::Toggle { table: "taskbar", key, .. }
            | Control::Choice { table: "taskbar", key, .. }
            | Control::Slider { table: "taskbar", key, .. } => Some(key),
            _ => None,
        })
        .collect();
    assert_eq!(
        keys,
        [
            "enabled", "shape", "width", "edge", "vertical_align", "autohide", "hide", "right_handle", "under",
            "monitors", "apps", "tray", "badges", "start_logo", "start", "search", "apps_button", "workspaces", "clean_desktop", "apps_layout", "mic",
            "network", "net_speed", "sound", "language", "battery", "quick", "clock",
            "wheel_volume", "desktop", "desktop_line", "zoom", "snow", "effect", "snow_wind", "snow_density", "speed", "height", "icons", "gap",
        ]
    );
}

#[test]
fn choice_options_are_valid_values() {
    for page in pages() {
        for r in page.rows {
            if let Control::Choice { table, key, options, .. } = r.control {
                for (v, _) in options {
                    assert!(crate::config::parse(&set_value("", table, key, &toml_string(v))).is_ok(), "{table}.{key} = {v}");
                }
            }
        }
    }
}

#[test]
fn panels_switch_back_on_in_their_usual_place() {
    let cur = ["music", "clipboard"].map(String::from);
    assert_eq!(toggle_panel(&cur, "taskmgr", true), ["music", "taskmgr", "clipboard"]);
    assert_eq!(toggle_panel(&cur, "music", false), ["clipboard"]);
    assert_eq!(toggle_panel(&cur, "music", true), ["music", "clipboard"]);
}

fn cards_of(title: &str) -> Vec<std::ops::Range<usize>> {
    cards(&pages().into_iter().find(|p| p.title == title).expect("page").rows)
}

#[test]
fn rows_are_grouped_into_cards() {
    assert_eq!(cards_of("General"), [0..4, 4..10, 10..13, 13..17, 17..18, 18..19]);
    // The theme cards stand alone; sizes and corners each have their own card.
    assert_eq!(cards_of("Appearance"), [0..1, 1..10, 10..15, 15..18]);
    let behaviour = cards_of("Behaviour");
    assert_eq!(behaviour, [0..2, 2..3, 3..6]);
    assert_eq!(cards_of("Sounds"), [0..3, 3..4, 4..5]);
    assert_eq!(cards_of("Data & about"), [0..1, 1..2, 2..3]);
    let tabs = cards_of("Tabs");
    assert_eq!(tabs[0], 0..PANELS.len(), "tabs on and off share the first card");
}

#[test]
fn settings_search_finds_advanced_rows_across_pages() {
    let all = pages();
    let hidden = visible_rows(&all, 0, "", false);
    assert!(hidden.iter().all(|(_, _, r)| !r.advanced));
    let shown = visible_rows(&all, 0, "", true);
    assert!(shown.len() > hidden.len());
    let hits = visible_rows(&all, 0, "leaving", false);
    assert!(hits.iter().any(|(_, _, r)| r.label == "Close after leaving"));

    let mut off = Config::default();
    off.general.updates = false;
    let general_rows = &all.iter().find(|p| p.title == "General").unwrap().rows;
    let auto_upd = general_rows.iter().find(|r| r.label == "Auto-update").unwrap();
    assert_eq!(auto_upd.disabled_by(&off), Some("Look for updates"));
    off.general.updates = true;
    assert_eq!(auto_upd.disabled_by(&off), None);
}

#[test]
fn every_row_is_in_exactly_one_card() {
    for page in pages() {
        let all: Vec<usize> = cards(&page.rows).into_iter().flatten().collect();
        assert_eq!(all, (0..page.rows.len()).collect::<Vec<_>>(), "{}", page.title);
    }
}

#[test]
fn each_page_has_its_own_colour_and_a_subtitle() {
    let all = pages();
    for (i, a) in all.iter().enumerate() {
        assert!(!a.subtitle.is_empty(), "{}", a.title);
        assert_eq!(a.colour.3, 0xFF, "{}", a.title);
        for b in &all[i + 1..] {
            assert_ne!(a.colour, b.colour, "{} and {}", a.title, b.title);
        }
    }
}

#[test]
fn every_language_is_offered_after_following_windows() {
    let all = languages();
    assert_eq!(all.len(), 14);
    assert!(all.iter().any(|&(v, name)| v == "he" && name == "עברית"));
    assert_eq!(all[0], ("system", "Same as Windows"));
    assert!(all.iter().any(|&(v, name)| v == "zh-CN" && name == "简体中文"));
    for (v, _) in &all {
        let text = set_value("", "general", "language", &toml_string(v));
        assert_eq!(crate::config::parse(&text).expect("language parses").general.language, *v);
        assert_eq!(chosen_language(v), *v);
    }
    assert_eq!(chosen_language("tlh"), "system");
    assert_eq!(chosen_language("PT-br"), "pt-BR");
}

#[test]
fn slider_snaps_to_its_step() {
    assert_eq!(slider_value(0.0, 0.0, 1000.0, 50.0), 0.0);
    assert_eq!(slider_value(0.26, 0.0, 1000.0, 50.0), 250.0);
    assert_eq!(slider_value(2.0, 4.0, 12.0, 1.0), 12.0);
    assert_eq!(slider_toml(250.0, 50.0), "250");
}
