//! Direct2D renderer for Option B — Floating Corner Toast Stack (Valtro Glass).
//! Supports hero thumbnails, app logo overrides, hover-expand body + inline action pills,
//! and swipe-right fade/translate. Uses Segoe MDL2 / Fluent icons only (zero emojis).

use std::mem::ManuallyDrop;
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Bitmap1, ID2D1Layer,
};

use super::store::NotifItem;
use super::toast_xml;
use crate::config::{Backdrop, BarStyleSpec, IslandCfg, Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::render::GlassPolicy;
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const CARD_W: f32 = 348.0;
pub const CARD_GAP: f32 = 10.0;
pub const CARD_PAD: f32 = 14.0;
pub const CARD_RADIUS: f32 = 18.0;
pub const MARGIN_EDGE: f32 = 14.0;
pub const HERO_H: f32 = 76.0;
pub const SWIPE_DISMISS_DIP: f32 = 72.0;
const BTN_H: f32 = 26.0;
const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_MUTE: char = '\u{E7ED}';
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_OPEN: char = '\u{E8A7}';
const GLYPH_LINK: char = '\u{E71B}';
const GLYPH_SNOOZE: char = '\u{E823}';
const GLYPH_CHECK: char = '\u{E73E}';
const GLYPH_REPLY: char = '\u{E97A}';

#[derive(Clone, Debug, PartialEq)]
pub enum ToastAction { Open(u32), OpenUrl(u32, String), Snooze(u32), MarkRead(u32), Reply(u32), Dismiss(u32), Mute(u32) }

impl ToastAction {
    pub fn id(&self) -> u32 {
        match *self {
            Self::Open(id) | Self::OpenUrl(id, _) | Self::Snooze(id) | Self::MarkRead(id)
            | Self::Reply(id) | Self::Dismiss(id) | Self::Mute(id) => id,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ToastHit { pub rect: RectF, pub action: ToastAction }

#[derive(Clone, Debug)]
pub struct ToastEntry {
    pub item: NotifItem, pub remaining_ms: u64, pub total_ms: Option<u64>,
    pub hovered: bool, pub hover_x: Option<f32>, pub age_label: String,
    pub expand_t: f32, pub swipe_x: f32, pub has_hero: bool,
}

#[derive(Default)]
pub struct ToastAssets<'a> { pub hero: Option<&'a ID2D1Bitmap1>, pub logo: Option<&'a ID2D1Bitmap1> }

pub fn snow_spec(island: &IslandCfg, hover_x: Option<f32>) -> SnowSpec {
    SnowSpec {
        cap_h: 6.4, corner_r: CARD_RADIUS, frost_corners: true, density: island.snow_density,
        effect: island.effect, wind: island.snow_wind, hover_x, accumulation: 1.0,
        outer_cap: true, flat_top: false,
    }
}

pub fn peek_for(island: &IslandCfg) -> f32 {
    if island.snow { WinterSnow::outer_peek_dip(snow_spec(island, None)) } else { 0.0 }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn card_height(item: &NotifItem, has_hero: bool, expand_t: f32) -> f32 {
    let mut h = 112.0;
    if has_hero { h += HERO_H; }
    if !item.attribution.is_empty() { h += 15.0; }
    if !item.body.trim().is_empty() { h += 18.0 + 34.0 * expand_t.clamp(0.0, 1.0); }
    h
}

pub fn stack_height(entries: &[ToastEntry], peek: f32) -> f32 {
    if entries.is_empty() { return 0.0; }
    let sum: f32 = entries.iter().map(|e| card_height(&e.item, e.has_hero, e.expand_t)).sum();
    let gaps = entries.len().saturating_sub(1) as f32;
    sum + peek + (CARD_GAP + peek) * gaps
}

/// Resolves up to `max_n` (capped at 4) compact inline action pills for a notification item.
pub fn resolve_pills(item: &NotifItem, max_n: usize) -> Vec<(&'static str, char, ToastAction, bool)> {
    let url = toast_xml::extract_urls(&format!("{} {} {}", item.attribution, item.title, item.body)).into_iter().next();
    let raw = if item.actions.is_empty() {
        toast_xml::build_default_actions(&item.app, &item.title, &item.body, &item.attribution)
    } else {
        item.actions.clone()
    };
    let mut out = Vec::new();
    let cap = max_n.min(4);
    for label in raw {
        if out.len() >= cap { break; }
        let k = label.trim().to_ascii_lowercase();
        let entry = match k.as_str() {
            "open url" | "open link" | "view" => match &url {
                Some(u) => (tr("Open URL"), GLYPH_LINK, ToastAction::OpenUrl(item.id, u.clone()), true),
                None => (tr("Open"), GLYPH_OPEN, ToastAction::Open(item.id), true),
            },
            "reply" => (tr("Reply"), GLYPH_REPLY, ToastAction::Reply(item.id), true),
            "snooze" => (tr("Snooze"), GLYPH_SNOOZE, ToastAction::Snooze(item.id), false),
            "mark read" | "mark as read" => (tr("Mark Read"), GLYPH_CHECK, ToastAction::MarkRead(item.id), false),
            "dismiss" | "close" => (tr("Dismiss"), GLYPH_CLOSE, ToastAction::Dismiss(item.id), false),
            _ => (tr("Open"), GLYPH_OPEN, ToastAction::Open(item.id), true),
        };
        if !out.iter().any(|(_, _, a, _)| std::mem::discriminant(a) == std::mem::discriminant(&entry.2)) {
            out.push(entry);
        }
    }
    if out.is_empty() {
        out.push((tr("Dismiss"), GLYPH_CLOSE, ToastAction::Dismiss(item.id), false));
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn draw_stack(
    p: &mut Painter, full: RectF, theme: &Theme, spec: BarStyleSpec, island: &IslandCfg,
    now_ms: u64, entries: &[ToastEntry], assets: &[ToastAssets<'_>],
) -> Vec<ToastHit> {
    let mut hits = Vec::new();
    let dark = theme.text.0 > 128;
    let base_fill = if GlassPolicy::host_backdrop_supported() && theme.backdrop != Backdrop::Solid {
        Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xCE))
    } else {
        Rgba(0x16, 0x16, 0x1A, 0xEE)
    };
    let rim = Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x28 } else { 0x50 }));
    let peek = peek_for(island);
    let mut y = full.y + full.h;
    for (idx, entry) in entries.iter().enumerate().rev() {
        let a = assets.get(idx).unwrap_or(&ToastAssets { hero: None, logo: None });
        let ch = card_height(&entry.item, entry.has_hero && a.hero.is_some(), entry.expand_t);
        y -= ch;
        let r = RectF { x: full.x, y, w: full.w, h: ch };
        draw_card(p, r, theme, spec, island, peek, now_ms, base_fill, rim, entry, a, &mut hits);
        y -= CARD_GAP + peek;
    }
    hits
}

fn draw_hero_banner(p: &mut Painter, bmp: &ID2D1Bitmap1, r: RectF, h: f32, radius: f32) {
    unsafe {
        let size = bmp.GetSize();
        if size.width <= 0.0 || size.height <= 0.0 { return; }
        let Ok(geo) = p.ctx.GetFactory().and_then(|f| f.CreatePathGeometry()) else { return };
        let Ok(sink) = geo.Open() else { return };
        let rad = radius.min(h * 0.5).min(r.w * 0.5);
        sink.BeginFigure(Vector2 { x: r.x, y: r.y + h }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(Vector2 { x: r.x, y: r.y + rad });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 { x: r.x + rad, y: r.y }, size: D2D_SIZE_F { width: rad, height: rad },
            rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(Vector2 { x: r.x + r.w - rad, y: r.y });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 { x: r.x + r.w, y: r.y + rad }, size: D2D_SIZE_F { width: rad, height: rad },
            rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddLine(Vector2 { x: r.x + r.w, y: r.y + h });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        if let Ok(brush) = p.ctx.CreateBitmapBrush(bmp, None, None) {
            let s = (r.w / size.width).max(h / size.height);
            let (dx, dy) = ((r.w - size.width * s) * 0.5, (h - size.height * s) * 0.5);
            brush.SetTransform(&Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + dx, m32: r.y + dy });
            p.ctx.FillGeometry(&geo, &brush, None);
        }
    }
    p.fill_gradient_round_rect(
        RectF { x: r.x, y: r.y + h - 24.0, w: r.w, h: 24.0 }, 0.0,
        Vector2 { x: r.x, y: r.y + h - 24.0 }, Vector2 { x: r.x, y: r.y + h },
        &[(0.0, Rgba(0, 0, 0, 0)), (1.0, Rgba(0, 0, 0, 0x88))],
    );
    p.fill_rect(RectF { x: r.x, y: r.y + h - 1.0, w: r.w, h: 1.0 }, Rgba(0xFF, 0xFF, 0xFF, 0x18));
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    p: &mut Painter, r: RectF, theme: &Theme, spec: BarStyleSpec, island: &IslandCfg,
    peek: f32, now_ms: u64, fill: Rgba, rim: Rgba, entry: &ToastEntry,
    assets: &ToastAssets<'_>, hits: &mut Vec<ToastHit>,
) {
    let sliding = entry.swipe_x > 0.5;
    let mut prev_tx = Matrix3x2::default();
    if sliding {
        let opacity = (1.0 - entry.swipe_x / 180.0).clamp(0.18, 1.0);
        unsafe {
            p.ctx.GetTransform(&mut prev_tx);
            let t = Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: entry.swipe_x, m32: 0.0 } * prev_tx;
            p.ctx.SetTransform(&t);
            let lp = D2D1_LAYER_PARAMETERS1 {
                contentBounds: windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                    left: r.x - 4.0, top: r.y - peek - 4.0, right: r.x + r.w + 4.0, bottom: r.y + r.h + 4.0,
                },
                geometricMask: ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 },
                opacity, opacityBrush: ManuallyDrop::new(None), layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            p.ctx.PushLayer(&lp, None::<&ID2D1Layer>);
        }
    }
    let it = &entry.item;
    let acc = theme.accent;
    let fill = if entry.hovered { Rgba(fill.0.saturating_add(10), fill.1.saturating_add(10), fill.2.saturating_add(12), fill.3.max(0xDC)) } else { fill };
    p.round_rect(r, CARD_RADIUS, fill);
    if island.snow { WinterSnow::paint_back(p, r, snow_spec(island, entry.hover_x), now_ms); }
    let hero_drawn = entry.has_hero && assets.hero.is_some();
    if let Some(bmp) = assets.hero.filter(|_| entry.has_hero) { draw_hero_banner(p, bmp, r, HERO_H, CARD_RADIUS); }
    p.sheen(r, CARD_RADIUS, Rgba(0xFF, 0xFF, 0xFF, 0xFF), spec.sheen_alpha.max(18));
    p.round_rect_stroke(r, CARD_RADIUS, 1.0, if entry.hovered { faint(acc, 0x88) } else { rim });
    if !sliding { hits.push(ToastHit { rect: r, action: ToastAction::Open(it.id) }); }

    let head_y = r.y + if hero_drawn { HERO_H + 8.0 } else { 10.0 };
    let icon_r = RectF { x: r.x + CARD_PAD, y: head_y, w: 18.0, h: 18.0 };
    match assets.logo.cloned().or_else(|| crate::ui::app_icons::get(&it.aumid)) {
        Some(bmp) => p.image(&bmp, icon_r, 4.0),
        None => p.icon(GLYPH_BELL, icon_r, 12.5, acc),
    }
    let meta = if entry.age_label.is_empty() { it.app.clone() } else { format!("{} · {}", it.app, entry.age_label) };
    let meta_w = if hero_drawn { r.w - CARD_PAD * 2.0 - 25.0 } else { r.w - 108.0 };
    p.text(&meta, RectF { x: icon_r.x + 25.0, y: head_y, w: meta_w, h: 18.0 }, &TextStyle { size: 11.0, weight: 600, color: theme.subtext, ellipsis: true, ..TextStyle::default() });
    let btn_y = if hero_drawn { r.y + 8.0 } else { head_y - 2.0 };
    let btn_close = RectF { x: r.x + r.w - CARD_PAD - 22.0, y: btn_y, w: 22.0, h: 22.0 };
    let btn_mute = RectF { x: btn_close.x - 25.0, y: btn_y, w: 22.0, h: 22.0 };
    let icon_fg = if hero_drawn {
        p.circle(btn_mute.x + 11.0, btn_mute.y + 11.0, 11.0, Rgba(0, 0, 0, 0x8C));
        p.circle(btn_close.x + 11.0, btn_close.y + 11.0, 11.0, Rgba(0, 0, 0, 0x8C));
        Rgba(0xFF, 0xFF, 0xFF, 0xEE)
    } else { theme.subtext };
    p.icon(GLYPH_MUTE, btn_mute, 10.5, icon_fg);
    p.icon(GLYPH_CLOSE, btn_close, 10.0, icon_fg);
    if !sliding {
        hits.push(ToastHit { rect: btn_mute, action: ToastAction::Mute(it.id) });
        hits.push(ToastHit { rect: btn_close, action: ToastAction::Dismiss(it.id) });
    }

    let (tx, tw, mut ty) = (r.x + CARD_PAD, r.w - CARD_PAD * 2.0, head_y + 23.0);
    p.text(&it.title, RectF { x: tx, y: ty, w: tw, h: 20.0 }, &TextStyle { size: 13.5, weight: 700, color: theme.text, ellipsis: true, ..TextStyle::default() });
    ty += 21.0;
    if !it.body.trim().is_empty() {
        let bh = 18.0 + 34.0 * entry.expand_t.clamp(0.0, 1.0);
        let body_col = faint(theme.text, 0xCC);
        if entry.expand_t > 0.05 {
            p.push_clip(RectF { x: tx, y: ty, w: tw, h: bh });
            if let Some(layout) = p.lines(&it.body, tw, &TextStyle { size: 11.8, color: body_col, ellipsis: false, ..TextStyle::default() }) {
                p.draw_lines(&layout, tx, ty, body_col);
            }
            p.pop_clip();
        } else {
            p.text(it.body.lines().next().unwrap_or(""), RectF { x: tx, y: ty, w: tw, h: 17.0 }, &TextStyle { size: 11.8, color: body_col, ellipsis: true, ..TextStyle::default() });
        }
        ty += bh;
    }
    if !it.attribution.is_empty() {
        p.text(&it.attribution, RectF { x: tx, y: ty, w: tw, h: 14.0 }, &TextStyle { size: 10.5, color: acc, ellipsis: true, ..TextStyle::default() });
    }

    let pills = resolve_pills(it, if entry.hovered || entry.expand_t > 0.15 { 4 } else { 2 });
    let (gap, by, pw) = (6.0, r.y + r.h - BTN_H - 12.0, (tw - 6.0 * (pills.len().saturating_sub(1) as f32)) / pills.len() as f32);
    for (i, (label, glyph, act, primary)) in pills.into_iter().enumerate() {
        let br = RectF { x: tx + i as f32 * (pw + gap), y: by, w: pw, h: BTN_H };
        p.round_rect(br, BTN_H * 0.5, if primary { faint(acc, 0x36) } else { faint(theme.text, 0x16) });
        if primary { p.round_rect_stroke(br, BTN_H * 0.5, 1.0, faint(acc, 0x70)); }
        p.icon(glyph, RectF { x: br.x + 6.0, y: br.y, w: 12.0, h: br.h }, 9.0, if primary { theme.text } else { theme.subtext });
        p.text(label, RectF { x: br.x + 16.0, y: br.y, w: (br.w - 20.0).max(8.0), h: br.h }, &TextStyle { size: 10.5, weight: 600, color: if primary { theme.text } else { theme.subtext }, align: Align::Center, ellipsis: true, ..TextStyle::default() });
        if !sliding { hits.push(ToastHit { rect: br, action: act }); }
    }
    if let Some(total) = entry.total_ms.filter(|&t| t > 0) {
        let (px, fw, py) = (r.x + CARD_RADIUS, r.w - CARD_RADIUS * 2.0, r.y + r.h - 4.0);
        let pw = fw * (entry.remaining_ms as f32 / total as f32).clamp(0.0, 1.0);
        p.round_rect(RectF { x: px, y: py, w: fw, h: 2.5 }, 1.25, faint(theme.text, 0x18));
        if pw > 1.0 { p.round_rect(RectF { x: px, y: py, w: pw, h: 2.5 }, 1.25, if entry.hovered { faint(acc, 0x88) } else { acc }); }
    }
    if island.snow {
        let wx = snow_spec(island, entry.hover_x);
        WinterSnow::paint_cap(p, r, wx, now_ms);
        if peek > 0.5 { WinterSnow::paint_outer_cap(p, RectF { x: r.x, y: (r.y - peek).max(0.0), w: r.w, h: peek + 6.0 }, wx, now_ms); }
    }
    if sliding { unsafe { p.ctx.PopLayer(); p.ctx.SetTransform(&prev_tx); } }
}

#[cfg(test)]
#[path = "toast_draw_tests.rs"]
mod tests;
