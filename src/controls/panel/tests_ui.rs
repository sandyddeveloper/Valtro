use super::cards::{APP_ROW_H, BRIGHTNESS_BODY_H, CARD_PAD, VOLUME_CARD_H, app_row_rects, left_cards, screen_name};
use super::model::present_first;
use super::tests::state;
use super::*;

#[test]
#[ignore = "a picture for the README"]
fn picture_controls() {
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState {
        volume: Some((0.62, false)),
        brightness: Some(0.8),
        bluetooth: Some(true),
        airplane: Some(false),
        energy_saver: Some(false),
        night_light: Some(true),
        hotspot: Some(false),
        nearby: Some(false),
        battery: Some((84, false)),
        outputs: vec![crate::controls::audio::Output { id: String::new(), name: "Speakers".into(), default: true }],
        ..state()
    });
    crate::ui::painter::shot::tab(PanelId::Controls, |p, area, hits| c.draw(p, area, hits));
}

/// A desktop PC on a cable: no radios, battery, microphone or brightness.
#[test]
fn a_pc_without_any_of_it_shows_grey_tiles_that_do_nothing() {
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState { volume: Some((0.4, false)), ..ControlsState::default() });
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("controls-bare", 528, 202, |p| c.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, &mut hits));
    let has = |a: CtlAction| hits.iter().any(|h| matches!(&h.action, Action::Ctl(b) if *b == a));
    for id in [TileId::Wifi, TileId::Bluetooth, TileId::Airplane, TileId::EnergySaver] {
        assert!(!has(CtlAction::Toggle(id)) && !has(CtlAction::More(id)), "{id:?}");
    }
    assert!(has(CtlAction::Toggle(TileId::LiveCaptions)));
    // What there is fills the first places.
    let order = present_first(tiles(c.state.as_ref().unwrap()));
    let ids: Vec<TileId> = order.iter().take(5).map(|t| t.id).collect();
    assert_eq!(ids, [TileId::Accessibility, TileId::LiveCaptions, TileId::Cast, TileId::Project, TileId::Wifi]);
}

#[test]
fn the_brightness_slider_has_room_below_it_in_its_card() {
    // The open island's usual left column (the default 260 tall island).
    let left = RectF { x: 0.0, y: 0.0, w: 220.0, h: 166.0 };
    let (v, b) = left_cards(left);
    assert_eq!(v.h, VOLUME_CARD_H, "no empty space under the output");
    assert_eq!(b.y + b.h, left.y + left.h);
    // The slider's knob stands out of its bar: it keeps clear of the edge.
    assert!(b.h - BRIGHTNESS_BODY_H >= 2.0 * CARD_PAD, "{}", b.h);
}

#[test]
fn the_screen_chip_shows_only_with_two_screens_and_switches_them() {
    use crate::controls::display::Screen;
    let mut c = ControlsPanel::new();
    let mut hits = Vec::new();
    let area = RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 };
    let switch = |hits: &Vec<HitRegion>| hits.iter().any(|h| matches!(&h.action, Action::Ctl(CtlAction::SwitchScreen)));
    c.state = Some(ControlsState { brightness: Some(0.5), screen: Some(Screen::BuiltIn), screens: 1, ..state() });
    crate::ui::painter::shot::take("controls-one-screen", 528, 202, |p| c.draw(p, area, &mut hits));
    assert!(!switch(&hits));
    hits.clear();
    c.state = Some(ControlsState { brightness: Some(0.5), screen: Some(Screen::External(0)), screens: 2, ..state() });
    crate::ui::painter::shot::take("controls-two-screens", 528, 202, |p| c.draw(p, area, &mut hits));
    assert!(switch(&hits));
    assert_eq!(screen_name(Screen::External(1)), "Screen 2");
}

#[test]
fn an_app_slider_being_dragged_keeps_its_place() {
    let app = |level| crate::controls::audio::AppVolume { key: "k".into(), name: "App".into(), level, muted: false };
    let incoming = ControlsState { apps: vec![app(0.1)], ..state() };
    assert_eq!(merged(incoming, Some((Slider::App(0), 0.7))).apps[0].level, 0.7);
}

#[test]
fn five_outputs_fit_at_once_and_more_scroll_into_reach() {
    let out = |i| crate::controls::audio::Output { id: format!("id-{i}"), name: format!("Device {i}"), default: i == 6 };
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState { outputs: (0..7).map(out).collect(), ..state() });
    c.outputs_open = true;
    let area = RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 };
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("controls-outputs-top", 528, 202, |p| c.draw(p, area, &mut hits));
    let picked = |hits: &[HitRegion], idx| hits.iter().any(|h| matches!(&h.action, Action::Ctl(CtlAction::PickOutput(i)) if *i == idx));
    for i in 0..5 {
        assert!(picked(&hits, i), "output {i} should be clickable without scrolling");
    }
    c.on_hover(50.0, 80.0);
    assert!(c.smooth_wheel());
    assert!(c.on_wheel(-240));
    hits.clear();
    crate::ui::painter::shot::take("controls-outputs-scrolled", 528, 202, |p| c.draw(p, area, &mut hits));
    assert!(picked(&hits, 6), "output 6 should be clickable after scrolling");
}

#[test]
fn per_app_mute_glyph_and_slider_do_not_overlap_and_toggle_safely() {
    // Check geometry at the minimum open island width (520 DIP).
    let body = RectF { x: 14.0, y: 36.0, w: crate::layout::OPEN_WIDTH_MIN - 28.0, h: 150.0 };
    let (mute, bar) = app_row_rects(body, body.y);
    assert!(mute.x >= body.x && mute.x + mute.w <= bar.x, "mute button sits left of slider without overlap");
    assert!(bar.x + bar.w <= body.x + body.w + 1e-4 && bar.w > 100.0, "slider stays inside body");
    assert!(mute.y >= body.y && mute.y + mute.h <= body.y + APP_ROW_H);

    let app = |k: &str, name: &str, muted| crate::controls::audio::AppVolume {
        key: k.into(),
        name: name.into(),
        level: 0.6,
        muted,
    };
    let mut c = ControlsPanel::new();
    c.state = Some(ControlsState { apps: vec![app("a.exe", "Alpha", false), app("b.exe", "Beta", true)], ..state() });
    c.apps_open = true;
    let area = RectF { x: 0.0, y: 0.0, w: crate::layout::OPEN_WIDTH_MIN, h: 202.0 };
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("controls-apps-mute", 520, 202, |p| c.draw(p, area, &mut hits));
    assert!(hits.iter().any(|h| !h.drag && matches!(h.action, Action::Ctl(CtlAction::AppMute(0)))));
    assert!(hits.iter().any(|h| !h.drag && matches!(h.action, Action::Ctl(CtlAction::AppMute(1)))));

    // Toggle muting optimistically and safely ignore out-of-bounds indices.
    assert!(c.toggle_app_mute(0));
    assert!(c.state.as_ref().unwrap().apps[0].muted);
    assert!(c.toggle_app_mute(1));
    assert!(!c.state.as_ref().unwrap().apps[1].muted);
    assert!(!c.toggle_app_mute(99));
}
