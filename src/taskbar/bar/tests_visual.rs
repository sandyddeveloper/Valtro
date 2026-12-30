use super::draw::{Look, paint};
use super::draw_items::{battery_spots, highlight_rect, icon_scale, pill_rect, speed_spots, tray_highlight};
use super::snow::DockSnow;
use super::types::{
    BarScene, DOCK_RADIUS, HIGHLIGHT_EDGE, ICON, Mic, Net, SPEED_GAP, SPEED_TEXT_MAX, Sound, TaskCell, WIDE_INSET, centred,
};
use crate::config::{Rgba, StartLogo, Theme};
use crate::layout::RectF;
use crate::taskbar::geometry::Side;
use crate::taskbar::layout::{BUTTON_W, Contents, SPEED_ALONE_LEN, SPEED_LEN, TRAY_W, layout_dock};
use crate::taskbar::lens::{GROWTH, Lens};
use crate::ui::painter::Painter;

#[test]
fn a_grown_icon_stays_inside_its_highlight_and_both_inside_the_dock() {
    for thick in [32.0, 36.0, 48.0, 72.0] {
        let cell = RectF { x: 0.0, y: 100.0, w: thick + Lens::full(0.0).swell(), h: 36.0 };
        let hl = highlight_rect(cell, Side::Left, 1.0 + GROWTH);
        let icon = centred(cell, ICON * (1.0 + GROWTH));
        assert!(hl.x >= cell.x + HIGHLIGHT_EDGE && hl.x + hl.w <= cell.x + cell.w - HIGHLIGHT_EDGE, "{thick}");
        assert!(icon.x >= hl.x + 3.0 && icon.y >= hl.y + 3.0, "{thick}");
    }
}

#[test]
fn the_highlight_is_a_square_around_the_icon_clear_of_the_pill() {
    for thick in [32.0, 40.0, 48.0, 72.0] {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let cell = if side.is_vertical() { RectF { x: 0.0, y: 100.0, w: thick, h: 36.0 } } else { RectF { x: 100.0, y: 0.0, w: 36.0, h: thick } };
            let (hl, icon) = (highlight_rect(cell, side, 1.0), centred(cell, ICON));
            let mid = |r: RectF| (r.x + r.w / 2.0, r.y + r.h / 2.0);
            assert_eq!((hl.w, mid(hl)), (hl.h, mid(icon)), "{thick} {side:?}");
            assert!(hl.w >= ICON + 4.0);
            let pill = pill_rect(cell, side, true, 1.0);
            let apart = pill.x + pill.w <= hl.x || hl.x + hl.w <= pill.x || pill.y + pill.h <= hl.y || hl.y + hl.h <= pill.y;
            assert!(apart, "{thick} {side:?}: {pill:?} {hl:?}");
            assert!(pill.x >= cell.x && pill.y >= cell.y && pill.x + pill.w <= cell.x + cell.w && pill.y + pill.h <= cell.y + cell.h);
        }
    }
    assert_eq!(highlight_rect(RectF { x: 0.0, y: 0.0, w: 40.0, h: 30.0 }, Side::Left, 1.0).w, 26.0);
}

#[test]
fn larger_icons_fit_in_the_dock_and_their_highlight() {
    assert_eq!(icon_scale(1.0, 48.0), 1.0);
    assert_eq!(icon_scale(1.3, 48.0), 1.3);
    assert_eq!(icon_scale(1.5, 32.0), 1.0);
    for thick in [32.0, 40.0, 48.0, 72.0] {
        for chosen in [1.0, 1.2, 1.5] {
            let k = icon_scale(chosen, thick);
            let cell = RectF { x: 100.0, y: 0.0, w: BUTTON_W * k, h: thick };
            let (hl, icon) = (highlight_rect(cell, Side::Bottom, k), centred(cell, ICON * k));
            assert!(hl.y >= HIGHLIGHT_EDGE && hl.y + hl.h <= thick - HIGHLIGHT_EDGE, "{thick} {chosen}");
            if k > 1.0 {
                assert!(icon.x >= hl.x + 2.9 && icon.y >= hl.y + 2.9, "{thick} {chosen}: {hl:?} {icon:?}");
            }
        }
    }
}

#[test]
fn the_speed_sits_in_the_middle_of_its_cell_with_even_sides() {
    let cell = RectF { x: 200.0, y: 0.0, w: TRAY_W + SPEED_LEN, h: 48.0 };
    for text_w in [22.0, 32.0, SPEED_TEXT_MAX] {
        let (icon, text) = speed_spots(cell, true, text_w);
        let (before, after) = (icon.x - cell.x, cell.x + cell.w - text - text_w);
        assert!((before - after).abs() < 0.01, "{text_w}: {before} {after}");
        assert!(before >= WIDE_INSET + 4.0, "{text_w}: room inside the highlight, {before}");
        assert_eq!(text - (icon.x + icon.w), SPEED_GAP);
    }
    let cell = RectF { w: SPEED_ALONE_LEN, ..cell };
    for text_w in [22.0, SPEED_TEXT_MAX] {
        let (_, text) = speed_spots(cell, false, text_w);
        let (before, after) = (text - cell.x, cell.x + cell.w - text - text_w);
        assert!((before - after).abs() < 0.01 && before >= WIDE_INSET + 3.0, "{text_w}: {before} {after}");
    }
}

#[test]
fn the_battery_sits_in_the_middle_of_its_highlight() {
    for thick in [32.0, 36.0, 48.0, 72.0] {
        let swollen = thick + Lens::full(0.0).swell();
        let cell = RectF { x: 100.0, y: 0.0, w: crate::taskbar::layout::BATTERY_LEN, h: swollen };
        let hl = tray_highlight(cell, Side::Bottom);
        let next = tray_highlight(RectF { w: TRAY_W, ..cell }, Side::Bottom);
        assert_eq!((hl.y, hl.h), (next.y, next.h), "{thick}");
        for text_w in [17.0, 24.0, 31.0] {
            let (icon, text) = battery_spots(cell, text_w);
            let (before, after) = (icon.x - hl.x, hl.x + hl.w - text - text_w);
            assert!((before - after).abs() < 0.01 && before >= 3.0, "{thick} {text_w}: {before} {after}");
        }
    }
    let cell = RectF { x: 0.0, y: 100.0, w: 46.0, h: 40.0 };
    assert_eq!(tray_highlight(cell, Side::Left), RectF { x: 4.0, y: 103.0, w: 38.0, h: 34.0 });
}

#[test]
fn the_running_pill_faces_the_screen_edge_and_grows_when_active() {
    let v = RectF { x: 0.0, y: 100.0, w: 40.0, h: 36.0 };
    assert_eq!(pill_rect(v, Side::Left, true, 1.0), RectF { x: 1.5, y: 110.0, w: 3.0, h: 16.0 });
    assert_eq!(pill_rect(v, Side::Right, false, 1.0), RectF { x: 35.5, y: 115.0, w: 3.0, h: 6.0 });
    let h = RectF { x: 100.0, y: 0.0, w: 36.0, h: 40.0 };
    assert_eq!(pill_rect(h, Side::Bottom, false, 1.0), RectF { x: 115.0, y: 35.5, w: 6.0, h: 3.0 });
    assert_eq!(pill_rect(h, Side::Top, true, 1.0), RectF { x: 110.0, y: 1.5, w: 16.0, h: 3.0 });
}

const THICK: f32 = 48.0;

/// The dock with made-up apps, at the bottom of `h` DIP.
fn picture(name: &str, h: f32, lens: impl Fn(f32) -> Lens) {
    use crate::ui::painter::shot;
    let app = |p: &mut Painter, glyph, c, (running, active), badge: Option<&str>| TaskCell {
        icon: Some(shot::app_icon(p, 40, glyph, c)),
        large: Some(shot::app_icon(p, 80, glyph, c)),
        badge: badge.map(Into::into),
        running,
        active,
        flashing: false,
    };
    let contents = Contents {
        search: true, tasks: 8, chevron: true, mic: true, lang: true, net: true,
        net_speed: true, battery: true, clock: true, desktop: true, ..Contents::default()
    };
    let w = layout_dock(THICK, 1200.0, false, contents, BUTTON_W).len.ceil();
    let lens = lens(w);
    let thick = THICK + lens.swell();
    let parts = layout_dock(thick, 1200.0, false, contents, BUTTON_W).moved(0.0, h - thick);
    shot::clear(name, w as u32, h as u32, |p| {
        let tasks = vec![
            app(p, '\u{E8B7}', Rgba(0xEA, 0xB3, 0x08, 0xFF), (true, false), None),
            app(p, '\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF), (true, true), None),
            app(p, '\u{E715}', Rgba(0x0E, 0xA5, 0xA5, 0xFF), (true, false), Some("3")),
            app(p, '\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF), (true, false), None),
            app(p, '\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF), (false, false), None),
            app(p, '\u{E70B}', Rgba(0x64, 0x74, 0x8B, 0xFF), (false, false), None),
            app(p, '\u{E756}', Rgba(0x22, 0x2A, 0x3A, 0xFF), (true, false), None),
            app(p, '\u{E7FC}', Rgba(0x22, 0xC5, 0x5E, 0xFF), (false, false), None),
        ];
        let theme = Theme::default();
        let scene = BarScene {
            clock: Some(crate::taskbar::clock::clock_text()),
            accent: theme.accent,
            hover: None,
            search: true,
            apps: true,
            workspaces: Some((1, 2)),
            mic: Some(Mic { muted: false, in_use: false }),
            lang: Some(crate::taskbar::lang::LangLabel { lang: "ENG".into(), region: "IN".into() }),
            start_logo: StartLogo::Accent,
            start: true,
            battery: Some((84, false)),
            net: Some(Net::Wifi(Some(3))),
            net_rates: Some((250.0, 125.0)),
            sound: Some(Sound::of(0.5, false)),
            quick: false,
            tasks,
            tray: Vec::new(),
            chevron: Some(false),
            desktop: true,
            desktop_line: true,
        };
        let look = Look {
            theme: &theme,
            side: Side::Bottom,
            style: crate::config::BarStyle::Win11,
            lens,
            hair: 0.5,
            icons: 1.0,
            radius: DOCK_RADIUS,
            snow: DockSnow::from_cfg(&crate::config::TaskbarCfg { snow: false, ..Default::default() }),
            outer_cap: false,
            drop_hint: None,
        };
        paint(p, &parts, RectF { x: 0.0, y: h - thick, w, h: thick }, &scene, &look);
    });
}

#[test]
#[ignore = "a picture for the README"]
fn picture_dock() {
    picture("dock", THICK, |_| Lens::default());
}

/// The pointer going along the dock: from 0.08 to 0.68 of it.
#[test]
#[ignore = "for scripts/film.py"]
fn film_dock() {
    const FRAMES: u32 = 44;
    for i in 0..FRAMES {
        let strength = (i.min(FRAMES - 1 - i) as f32 / 4.0).min(1.0);
        picture(&format!("film-dock-{i:03}"), THICK + 10.0, |w| Lens { at: w * (0.08 + 0.6 * i as f32 / (FRAMES - 1) as f32), strength, on: true });
    }
}

#[test]
fn swollen_hover_box_preserves_snow_cap_offset_and_fits_inside_capsule() {
    use super::layout_paint::hover_box;
    use super::types::BarHit;
    use crate::config::BarStyle;
    let spec = BarStyle::MacOs.spec();
    let pad = 12.0;
    let cell = RectF { x: 200.0, y: pad + 4.0, w: spec.button_w, h: 66.0 };
    let (hl, rad) = hover_box(cell, BarHit::Task(0), Side::Bottom, Some(70.0), 1.0, spec, 56.0);
    assert!(hl.y >= pad + 10.0, "app hover must stay clear below top snow padding: {hl:?}");
    let cell_center_y = pad + 70.0 / 2.0;
    assert!(((hl.y + hl.h / 2.0) - cell_center_y).abs() < 0.01, "app hover must stay vertically centered: {hl:?}");
    assert!((rad - hl.w.min(hl.h) / 2.0).abs() < 0.01);

    let chevron = RectF { x: 500.0, y: pad + 4.0, w: TRAY_W, h: 66.0 };
    let (chl, crad) = hover_box(chevron, BarHit::Chevron, Side::Bottom, Some(70.0), 1.0, spec, 56.0);
    assert!(chl.y >= pad + 6.0 + 2.0 && chl.y + chl.h <= pad + 70.0 - 6.0 - 2.0, "chevron hover must fit inside capsule: {chl:?}");
    assert!(chl.h <= 32.0, "compact tray glyph hover should stay compact: {chl:?}");
    assert!((crad - chl.w.min(chl.h) / 2.0).abs() < 0.01);

    let capsules = BarStyle::Capsules.spec();
    let cap_cell = RectF { x: 180.0, y: pad, w: capsules.button_w, h: 62.0 };
    assert_eq!(super::layout_paint::hover_target_thick(&Lens { on: true, strength: 0.0, at: 190.0 }, 52.0), None);
    assert!(super::layout_paint::hover_target_thick(&Lens { on: true, strength: 0.125, at: 190.0 }, 52.0).is_some());
    let (pre_hl, _) = hover_box(cap_cell, BarHit::Task(0), Side::Bottom, None, 1.0, capsules, 52.0);
    assert!((pre_hl.y + pre_hl.h / 2.0 - (pad + 31.0)).abs() < 0.01 && pre_hl.y >= pad + 4.0);

    let clock_cell = RectF { x: 640.0, y: pad, w: 72.0, h: 52.0 };
    let (ck_hl, ck_rad) = hover_box(clock_cell, BarHit::Clock, Side::Bottom, None, 1.0, capsules, 52.0);
    assert_eq!(ck_hl, RectF { x: 638.0, y: pad + 6.0, w: 76.0, h: 40.0 });
    assert!((ck_rad - 20.0).abs() < 0.01);

    let win11 = BarStyle::Win11.spec();
    let (w11_hl, w11_rad) = hover_box(clock_cell, BarHit::Clock, Side::Bottom, None, 1.0, win11, 48.0);
    assert_eq!(w11_hl, RectF { x: 638.0, y: pad + 6.0, w: 76.0, h: 40.0 });
    assert!((w11_rad - 10.0).abs() < 0.01);
}
