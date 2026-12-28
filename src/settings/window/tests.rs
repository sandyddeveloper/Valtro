//! Layout, rendering, switch animation, and hit-testing tests for the Settings window.

use std::time::{Duration, Instant};

use super::super::model::pages;
use super::super::widgets::Pointer;
use super::draw::{stack, support_spot};
use super::rows::ROW_H;
use super::win::under;
use super::{CARD_GAP, Hit, MIN_H, MIN_W, NAV_STEP, NAV_TOP, PAD, SIDEBAR_W, START_H, START_W, View};
use crate::config::{self, Config};
use crate::layout::RectF;

/// The window at its first size, less the title bar.
const W: f32 = START_W;
const H: f32 = START_H - 32.0;

fn view(title: &str, ptr: Pointer) -> View {
    let pages = pages();
    let page = pages.iter().position(|p| p.title == title).expect("page");
    let mut v = View { pages, page, cfg: Config::default(), scroll: 0.0, drag: None, provider: 0, apps_said: None, ptr, size: (W, H), flip: None, search: String::new(), search_focused: false, recording_shortcut: None, draft_action: crate::window::custom_hotkeys::ShortcutAction::MusicPlayPause, shortcut_err: None, shortcut_query: String::new(), shortcut_search_focused: false };
    v.clamp_scroll();
    v
}

fn drawn(name: &str, v: &View) -> Vec<(RectF, Hit)> {
    let mut hits = Vec::new();
    crate::ui::painter::shot::take(name, W as u32, H as u32, |p| v.draw(p, true, &mut hits));
    hits
}

#[test]
fn support_sits_at_the_sidebar_foot_only_when_it_fits_under_the_pages() {
    let n = pages().len();
    let r = support_spot(H, n).expect("room at the first size");
    assert!(r.y >= NAV_TOP + n as f32 * NAV_STEP, "under the last page");
    assert!(r.y + r.h <= H, "inside the window");
    assert_eq!(support_spot(NAV_TOP + n as f32 * NAV_STEP, n), None, "no room, no link");
}

#[test]
fn every_page_draws_inside_the_window() {
    for page in pages() {
        let hits = drawn("settings-any", &view(page.title, Pointer::default()));
        assert!(hits.iter().any(|(_, h)| !matches!(h, Hit::Nav(_))), "{}", page.title);
        for (r, h) in &hits {
            assert!(r.x >= 0.0 && r.x + r.w <= W && r.y + r.h > 0.0, "{}: {h:?} at {r:?}", page.title);
        }
    }
}

#[test]
fn a_flipped_switch_slides_from_its_old_side() {
    let mut v = view("General", Pointer::default());
    v.flip = Some(("general", "start_with_windows", true, Instant::now()));
    assert!(v.slid("general", "start_with_windows", true) < 0.2, "just flipped: still near off");
    assert_eq!(v.slid("general", "other", true), 1.0, "other switches stay put");
    assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "the change did not take: no slide");
    v.flip = Some(("general", "start_with_windows", false, Instant::now() - Duration::from_secs(1)));
    assert_eq!(v.slid("general", "start_with_windows", false), 0.0, "settled off");
}

#[test]
fn a_switch_flips_from_anywhere_on_its_row() {
    let hits = drawn("settings-general", &view("General", Pointer::default()));
    let (r, _) = hits.iter().find(|(_, h)| matches!(h, Hit::Toggle("general", "start_with_windows", _))).expect("switch row");
    assert!(r.w > W - SIDEBAR_W - 2.0 * PAD - 1.0 && r.h >= ROW_H, "{r:?}");
}

#[test]
fn taskbar_page_exposes_all_three_visual_style_cards() {
    let hits = drawn("settings-taskbar-styles", &view("Taskbar", Pointer::default()));
    let styles: Vec<&str> = hits
        .iter()
        .filter_map(|(_, h)| match h {
            Hit::DockStyle(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(styles, ["capsules", "macos", "win11"]);
}

/// Run with NP_SHOTS set to look at them.
/// Long and non-Latin text in the Settings window. Run alone with NP_SHOTS
/// set: it changes the app's language while it draws.
#[test]
#[ignore]
fn picture_settings_languages() {
    use crate::i18n::{Lang, set};
    for (lang, name) in [(Lang::Ja, "ja"), (Lang::Hi, "hi"), (Lang::De, "de"), (Lang::Ru, "ru"), (Lang::ZhCn, "zh"), (Lang::Ko, "ko"), (Lang::Es, "es"), (Lang::He, "he")] {
        set(lang);
        drawn(&format!("settings-taskbar-{name}"), &view("Taskbar", Pointer::default()));
    }
    set(Lang::En);
}

#[test]
#[ignore = "pictures to look at"]
fn picture_settings_about() {
    drawn("settings-about", &view("Data & about", Pointer::default()));
}

#[test]
#[ignore = "pictures to look at"]
fn picture_settings_ai() {
    let mut v = view("AI", Pointer::default());
    v.cfg.ai.hidden = vec!["poe".into(), "kimi".into()];
    v.cfg.ai.apps = vec![
        config::AiApp { name: "Claude".into(), target: r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude".into() },
        config::AiApp { name: "Phind".into(), target: "https://www.phind.com/".into() },
    ];
    v.apps_said = Some("The clipboard has no link or program path.");
    drawn("settings-ai", &v);
    v.scroll = f32::MAX;
    v.clamp_scroll();
    drawn("settings-ai-end", &v);
    let mut m = view("Music", Pointer::default());
    m.cfg.music.player = "Spotify.exe".into();
    drawn("settings-music", &m);
}

#[test]
#[ignore = "pictures to look at"]
fn picture_settings() {
    let at = |x: f32, y: f32| Pointer { at: Some((x, y)), down: false };
    drawn("settings-general", &view("General", at(600.0, 140.0)));
    let mut language = view("General", at(560.0, 560.0));
    language.scroll = f32::MAX;
    language.clamp_scroll();
    drawn("settings-language", &language);
    drawn("settings-appearance", &view("Appearance", at(120.0, 98.0)));
    drawn("settings-taskbar", &view("Taskbar", Pointer { at: Some((697.0, 282.0)), down: true }));
    drawn("settings-tabs", &view("Tabs", at(780.0, 190.0)));
    drawn("settings-data", &view("Data & about", at(330.0, 205.0)));
    drawn("settings-calendar", &view("Calendar", Pointer::default()));
    let mut narrow = view("Taskbar", at(330.0, 210.0));
    narrow.size = (MIN_W, MIN_H - 32.0);
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("settings-narrow", MIN_W as u32, (MIN_H - 32.0) as u32, |p| narrow.draw(p, true, &mut hits));
}

#[test]
fn rows_of_a_card_touch_and_cards_stand_apart() {
    let (ys, total) = stack(&[50.0, 64.0, 50.0, 120.0], &[0..2, 2..3, 3..4]);
    assert_eq!(ys, [0.0, 50.0, 114.0 + CARD_GAP, 164.0 + 2.0 * CARD_GAP]);
    assert_eq!(total, 284.0 + 2.0 * CARD_GAP);
    assert_eq!(stack(&[], &[]), (vec![], 0.0));
}

#[test]
fn the_pointer_is_over_the_topmost_thing() {
    let a = RectF { x: 0.0, y: 0.0, w: 100.0, h: 40.0 };
    let b = RectF { x: 60.0, y: 10.0, w: 20.0, h: 20.0 };
    let hits = [(a, Hit::Nav(0)), (b, Hit::OpenData)];
    assert_eq!(under(&hits, Some((70.0, 20.0))), Some(b));
    assert_eq!(under(&hits, Some((10.0, 20.0))), Some(a));
    assert_eq!(under(&hits, Some((10.0, 50.0))), None);
    assert_eq!(under(&hits, None), None);
}
