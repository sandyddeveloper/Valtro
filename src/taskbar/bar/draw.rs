//! Dock hit-testing, glass rim path, and scene painting coordinator.

use std::f32::consts::FRAC_PI_2;

use windows::Foundation::Numerics::Vector2;

use super::draw_items::{apps_icon, battery, clock, language, logo_colours, mic_look, net_look, net_speed, task, windows_logo, workspaces_icon};
use super::snow::DockSnow;
use super::types::{
    BarHit, BarScene, CHEVRON, DockDropHint, GLYPH_MORE, GLYPH_QUICK, GLYPH_SEARCH, ICON, MIC_ICON, RIM, SEARCH_ICON, TRAY_ICON, centred, chevron_glyph,
};
use crate::config::{BarStyle, Rgba, Theme};
use crate::layout::RectF;
use crate::render::snow::WinterSnow;
use crate::taskbar::geometry::Side;
use crate::taskbar::layout::{DOCK_PAD, DockParts};
use crate::taskbar::lens::Lens;
use crate::ui::painter::Painter;

/// The "Show desktop" strip with the dock's end after it: the pointer pushed
/// into the corner is on it (#108).
fn to_the_end(strip: RectF) -> RectF {
    if strip.w > strip.h { RectF { h: strip.h + DOCK_PAD, ..strip } } else { RectF { w: strip.w + DOCK_PAD, ..strip } }
}

/// Every clickable part, in DIPs.
pub(in crate::taskbar) fn hits_of(p: &DockParts) -> Vec<(RectF, BarHit)> {
    let mut v: Vec<(RectF, BarHit)> = has_room(p.start).then_some((p.start, BarHit::Start)).into_iter().collect();
    v.extend(p.search.map(|r| (r, BarHit::Search)));
    v.extend(p.apps.map(|r| (r, BarHit::Apps)));
    v.extend(p.workspaces.map(|r| (r, BarHit::Workspaces)));
    v.extend(p.tasks.iter().enumerate().map(|(i, r)| (*r, BarHit::Task(i))));
    v.extend(p.more.map(|r| (r, BarHit::More)));
    v.extend(p.chevron.map(|r| (r, BarHit::Chevron)));
    v.extend(p.tray.iter().enumerate().map(|(i, r)| (*r, BarHit::Tray(i))));
    v.extend(p.mic.map(|r| (r, BarHit::Mic)));
    v.extend(p.net.map(|r| (r, BarHit::Net)));
    v.extend(p.sound.map(|r| (r, BarHit::Sound)));
    v.extend(p.quick.map(|r| (r, BarHit::Quick)));
    v.extend(p.lang.map(|r| (r, BarHit::Lang)));
    v.extend(p.battery.map(|r| (r, BarHit::Battery)));
    v.extend(p.clock.map(|r| (r, BarHit::Clock)));
    v.extend(p.desktop.map(|r| (to_the_end(r), BarHit::Desktop)));
    v
}

/// Whether a part takes any room (Start can be switched off).
fn has_room(r: RectF) -> bool {
    r.w > 0.0 && r.h > 0.0
}

pub(in crate::taskbar) fn hit_at(hits: &[(RectF, BarHit)], x: f32, y: f32) -> Option<BarHit> {
    hits.iter().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|(_, h)| *h)
}

/// The lit rim's line, `inset` inside the glass: round one corner, along the
/// side facing the middle of the screen, and round the other.
pub(super) fn rim_path(body: RectF, radius: f32, inset: f32, side: Side) -> Vec<Vector2> {
    const ARC_STEPS: usize = 16;
    let len = if side.is_vertical() { body.h } else { body.w };
    let r = radius - inset;
    let corner = |i: usize| {
        let t = FRAC_PI_2 * i as f32 / ARC_STEPS as f32;
        (radius - r * t.sin(), radius - r * t.cos())
    };
    let start = (0..=ARC_STEPS).map(corner);
    let end = (0..=ARC_STEPS).rev().map(corner).map(|(d, a)| (d, len - a));
    start.chain(end).map(|(d, a)| rim_point(body, d, a, side)).collect()
}

/// The point `depth` below the lit side and `along` it.
fn rim_point(body: RectF, depth: f32, along: f32, side: Side) -> Vector2 {
    match side {
        Side::Left => Vector2 { x: body.x + body.w - depth, y: body.y + along },
        Side::Right => Vector2 { x: body.x + depth, y: body.y + along },
        Side::Top => Vector2 { x: body.x + along, y: body.y + body.h - depth },
        Side::Bottom => Vector2 { x: body.x + along, y: body.y + depth },
    }
}

/// How the dock is drawn; `hair` is one physical pixel (DIP).
pub(super) struct Look<'a> {
    pub theme: &'a Theme,
    pub side: Side,
    pub style: BarStyle,
    pub lens: Lens,
    pub hair: f32,
    /// The icon size chosen (see `icon_scale`).
    pub icons: f32,
    /// Its corners (DIP): square while it lies flat.
    pub radius: f32,
    pub snow: DockSnow,
    pub outer_cap: bool,
    pub drop_hint: Option<DockDropHint>,
}

impl Look<'_> {
    /// How much an icon in `cell` has grown: its size, and the pointer.
    pub(super) fn zoom(&self, cell: RectF) -> f32 {
        let (centre, len) = if self.side.is_vertical() { (cell.y + cell.h / 2.0, cell.h) } else { (cell.x + cell.w / 2.0, cell.w) };
        self.icons * self.lens.scale(centre, len)
    }
}

pub(super) fn paint(p: &mut Painter, parts: &DockParts, body: RectF, scene: &BarScene, look: &Look) {
    let (theme, side, hair) = (look.theme, look.side, look.hair);
    let spec = look.style.spec();
    if look.radius > 0.0 {
        p.sheen(body, look.radius, Rgba(0xFF, 0xFF, 0xFF, 0xFF), spec.sheen_alpha);
        p.round_rect_stroke(body, look.radius, hair, Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha));
    }
    let (lit, dark) = (rim_point(body, 0.0, 0.0, side), rim_point(body, look.radius, 0.0, side));
    p.fading_stroke(&rim_path(body, look.radius, hair / 2.0, side), hair, RIM, lit, dark);
    draw_capsules(p, parts, body, look);
    let snow_now = if look.snow.enabled { WinterSnow::now_ms() } else { 0 };
    let snow_spec = look.snow.spec(look.side, look.radius, look.outer_cap);
    if look.snow.enabled {
        WinterSnow::paint_back(p, body, snow_spec, snow_now);
    }
    let icon_k = spec.icon / ICON;
    if has_room(parts.start) {
        windows_logo(p, parts.start, logo_colours(scene.start_logo, scene.accent), look.zoom(parts.start) * icon_k);
    }
    if let Some(cell) = parts.search {
        p.icon(GLYPH_SEARCH, cell, SEARCH_ICON * look.zoom(cell) * icon_k, theme.text);
    }
    if let Some(cell) = parts.apps {
        apps_icon(p, cell, theme.text, look.zoom(cell) * icon_k);
    }
    if let (Some(cell), Some(ws)) = (parts.workspaces, scene.workspaces) {
        workspaces_icon(p, cell, scene.accent, theme.text, look.zoom(cell) * icon_k, ws);
    }
    for (cell, t) in parts.tasks.iter().zip(&scene.tasks) {
        task(p, *cell, t, scene.accent, look);
    }
    if let Some(more) = parts.more {
        p.icon(GLYPH_MORE, more, ICON * 0.75 * look.icons, theme.text);
    }
    let faint = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, 0x50);
    let d = parts.divider;
    let line = if side.is_vertical() {
        RectF { x: d.x + d.w * 0.3, y: d.y + d.h / 2.0, w: d.w * 0.4, h: 1.0 }
    } else {
        RectF { x: d.x + d.w / 2.0, y: d.y + d.h * 0.3, w: 1.0, h: d.h * 0.4 }
    };
    if d.w > 0.0 && d.h > 0.0 {
        p.round_rect(line, 0.5, faint);
    }
    if let (Some(cell), Some(open)) = (parts.chevron, scene.chevron) {
        p.icon(chevron_glyph(side, open), cell, CHEVRON, theme.text);
    }
    for (cell, bmp) in parts.tray.iter().zip(&scene.tray) {
        if let Some(bmp) = bmp {
            p.crisp_image(bmp, centred(*cell, TRAY_ICON));
        }
    }
    if let (Some(cell), Some(m)) = (parts.mic, scene.mic) {
        let (glyph, color) = mic_look(m, scene.accent, theme);
        p.icon(glyph, cell, MIC_ICON, color);
    }
    if let (Some(cell), Some(l)) = (parts.lang, &scene.lang) {
        language(p, cell, theme, l, side.is_vertical());
    }
    if let Some(cell) = parts.net {
        let icon = scene.net.map(|n| net_look(n, theme));
        match (icon, scene.net_rates) {
            (_, Some(rates)) => net_speed(p, cell, icon, rates, theme, side.is_vertical()),
            (Some((glyph, color)), None) => p.icon(glyph, cell, MIC_ICON, color),
            (None, None) => {}
        }
    }
    if let (Some(cell), Some(s)) = (parts.sound, scene.sound) {
        p.icon(s.glyph(), cell, MIC_ICON, theme.text);
    }
    if let Some(cell) = parts.quick.filter(|_| scene.quick) {
        p.icon(GLYPH_QUICK, cell, MIC_ICON, theme.text);
    }
    if let (Some(cell), Some(level)) = (parts.battery, scene.battery) {
        battery(p, cell, level, theme, side.is_vertical());
    }
    if let (Some(cell), Some(now)) = (parts.clock, &scene.clock) {
        clock(p, cell, theme, now);
    }
    if let Some(cell) = parts.desktop.filter(|_| scene.desktop_line) {
        p.round_rect(desktop_mark(cell, side), 1.0, faint);
    }
    if look.snow.enabled {
        WinterSnow::paint_cap(p, body, snow_spec, snow_now);
    }
    if let Some(hint) = look.drop_hint {
        draw_drop_hint(p, body, hint, look.theme, side.is_vertical());
    }
}

fn draw_drop_hint(p: &mut Painter, body: RectF, hint: DockDropHint, theme: &Theme, vertical: bool) {
    use crate::i18n::tr;
    use crate::ui::painter::{Align, TextStyle};
    let (glyph, label) = match hint {
        DockDropHint::Shelf => ('\u{E7B8}', tr("Drop to File Shelf")),
        DockDropHint::Phone => ('\u{E8EA}', tr("Send to Phone")),
    };
    let st = TextStyle { size: 11.5, weight: 700, color: theme.text, align: Align::Left, ..TextStyle::default() };
    let tw = p.text_width(label, &st).ceil();
    let pad_x = 12.0;
    let w = if vertical { (body.w - 8.0).max(24.0) } else { (tw + 38.0).min((body.w - 16.0).max(40.0)) };
    let h = (body.h - 10.0).clamp(24.0, 34.0);
    let r = if vertical {
        RectF { x: body.x + (body.w - w) / 2.0, y: body.y + (body.h - h) / 2.0, w, h }
    } else {
        RectF { x: body.x + body.w - w - 8.0, y: body.y + (body.h - h) / 2.0, w, h }
    };
    p.round_rect(r, h / 2.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xEC));
    p.round_rect_stroke(r, h / 2.0, 1.25, theme.accent);
    if vertical {
        p.icon(glyph, r, 15.0, theme.accent);
    } else {
        p.icon(glyph, RectF { x: r.x + pad_x, y: r.y, w: 16.0, h }, 14.0, theme.accent);
        p.text(label, RectF { x: r.x + pad_x + 20.0, y: r.y + (h - 16.0) / 2.0, w: r.w - pad_x - 26.0, h: 16.0 }, &st);
    }
}

/// Draws grouped translucent inner capsules around the status controls and clock when enabled.
fn draw_capsules(p: &mut Painter, parts: &DockParts, body: RectF, look: &Look) {
    let spec = look.style.spec();
    let vertical = look.side.is_vertical();
    let base = if look.theme.text.0 > 128 { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { look.theme.text };
    let fill = Rgba(base.0, base.1, base.2, spec.capsule_fill);
    let stroke = Rgba(base.0, base.1, base.2, spec.capsule_stroke);
    let draw_cap = |p: &mut Painter, bounds: RectF| {
        let r = if vertical {
            RectF { x: body.x + 5.0, y: (bounds.y - 1.0).max(body.y + 4.0), w: (body.w - 10.0).max(20.0), h: bounds.h + 2.0 }
        } else {
            RectF { x: (bounds.x - 2.0).max(body.x + 4.0), y: body.y + 6.0, w: bounds.w + 4.0, h: (body.h - 12.0).max(20.0) }
        };
        let rad = if spec.capsule_round { r.w.min(r.h) / 2.0 } else { 10.0 };
        p.round_rect(r, rad, fill);
        p.round_rect_stroke(r, rad, look.hair, stroke);
    };
    if let Some(sr) = parts.status_rect(vertical) {
        draw_cap(p, sr);
    }
    if spec.clock_capsule
        && let Some(cr) = parts.clock
    {
        draw_cap(p, cr);
    }
}

/// The "Show desktop" strip's short line across the dock, like the divider.
fn desktop_mark(cell: RectF, side: Side) -> RectF {
    const W: f32 = 2.0;
    if side.is_vertical() {
        RectF { x: cell.x + cell.w * 0.35, y: cell.y + (cell.h - W) / 2.0, w: cell.w * 0.3, h: W }
    } else {
        RectF { x: cell.x + (cell.w - W) / 2.0, y: cell.y + cell.h * 0.35, w: W, h: cell.h * 0.3 }
    }
}
