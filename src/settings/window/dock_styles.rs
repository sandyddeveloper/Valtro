//! Visual preview cards in Settings -> Taskbar for selecting the dock style live.

use super::super::widgets::{INSET, Look, Pointer, R_CARD, WHITE, faint, lit};
use super::Hit;
use crate::config::{BarStyle, Config, Rgba};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

const CARD_GAP: f32 = 12.0;
const CARD_TOP: f32 = 60.0;
const CARD_H: f32 = 96.0;
const LABEL_H: f32 = 24.0;

pub(super) const STYLES_H: f32 = CARD_TOP + CARD_H + 16.0;

/// Draws the three live visual style preview cards (`Frosted Capsules`, `macOS Dock`, `Win11 Strip`).
pub(super) fn draw_dock_styles(p: &mut Painter, ptr: &Pointer, r: RectF, cfg: &Config, hits: &mut Vec<(RectF, Hit)>) {
    let count = BarStyle::ALL.len() as f32;
    let w = ((r.w - 2.0 * INSET - (count - 1.0) * CARD_GAP) / count).max(150.0);
    let accent = cfg.active_theme().accent;
    let chosen = cfg.taskbar.style;
    for (i, style) in BarStyle::ALL.into_iter().enumerate() {
        let card = RectF { x: r.x + INSET + i as f32 * (w + CARD_GAP), y: r.y + CARD_TOP, w, h: CARD_H };
        let look = ptr.look(card);
        let ring = RectF { x: card.x - 3.5, y: card.y - 3.5, w: card.w + 7.0, h: card.h + 7.0 };
        if style == chosen {
            p.round_rect_stroke(ring, R_CARD + 2.0, 2.0, accent);
        } else if look != Look::Idle {
            p.round_rect_stroke(ring, R_CARD + 2.0, 1.5, lit(0x40, look));
        }
        draw_card_backdrop(p, card, accent);
        draw_mini_dock(p, card, style, cfg);
        draw_caption(p, card, tr(style.label_key()), style == chosen);
        p.round_rect_stroke(card, R_CARD - 1.0, 1.0, faint(0x20));
        if look == Look::Pressed {
            p.round_rect(card, R_CARD - 1.0, Rgba(0, 0, 0, 0x30));
        }
        hits.push((card, Hit::DockStyle(style.as_str())));
    }
}

fn draw_card_backdrop(p: &mut Painter, card: RectF, accent: Rgba) {
    p.push_clip(card);
    p.round_rect(card, R_CARD - 1.0, Rgba(0x16, 0x12, 0x24, 0xF2));
    p.glow(card.x + card.w * 0.80, card.y + 12.0, card.h * 0.7, Rgba(accent.0, accent.1, accent.2, 0x34));
    p.glow(card.x + card.w * 0.25, card.y + card.h, card.h * 0.8, Rgba(0x7B, 0x3F, 0xE4, 0x44));
    p.pop_clip();
}

fn draw_mini_dock(p: &mut Painter, card: RectF, style: BarStyle, cfg: &Config) {
    let spec = style.spec();
    let dock_h = match style {
        BarStyle::MacOs => 28.0,
        BarStyle::Capsules => 25.0,
        BarStyle::Win11 => 22.0,
    };
    let pad_x = match style {
        BarStyle::MacOs => 10.0,
        BarStyle::Capsules => 14.0,
        BarStyle::Win11 => 16.0,
    };
    let dock = RectF {
        x: card.x + pad_x,
        y: card.y + (card.h - LABEL_H - dock_h) / 2.0 + 4.0,
        w: card.w - 2.0 * pad_x,
        h: dock_h,
    };
    let rad = spec.radius * 0.55;
    let tint = cfg.active_theme().tint;
    p.round_rect(dock, rad, Rgba(tint.0, tint.1, tint.2, tint.3.max(0xCC)));
    p.sheen(dock, rad, WHITE, spec.sheen_alpha);
    p.round_rect_stroke(dock, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha));
    draw_mini_items(p, dock, style, cfg.active_theme().accent);
}

fn draw_mini_items(p: &mut Painter, dock: RectF, style: BarStyle, accent: Rgba) {
    let spec = style.spec();
    let icon = match style {
        BarStyle::MacOs => 13.0,
        BarStyle::Capsules => 11.5,
        BarStyle::Win11 => 10.0,
    };
    let gap = match style {
        BarStyle::MacOs => 5.5,
        BarStyle::Capsules => 4.8,
        BarStyle::Win11 => 4.2,
    };
    let mut x = dock.x + 8.0;
    let cy = dock.y + dock.h / 2.0;
    p.round_rect(RectF { x, y: cy - icon * 0.42, w: icon * 0.85, h: icon * 0.85 }, 2.0, accent);
    x += icon + gap;
    let apps = [
        (Rgba(0xEA, 0xB3, 0x08, 0xFF), false),
        (Rgba(0x3B, 0x82, 0xF6, 0xFF), true),
        (Rgba(0x0E, 0xA5, 0xA5, 0xFF), false),
    ];
    for (col, active) in apps {
        if active && !spec.dot_only {
            let tile = RectF { x: x - 2.0, y: cy - icon / 2.0 - 2.0, w: icon + 4.0, h: icon + 4.0 };
            p.round_rect(tile, 3.5, faint(0x22));
            if style == BarStyle::Capsules {
                p.round_rect_stroke(tile, 3.5, 0.8, Rgba(accent.0, accent.1, accent.2, 0x55));
            }
        }
        let r = if style == BarStyle::MacOs { icon * 0.48 } else { 2.8 };
        p.round_rect(RectF { x, y: cy - icon / 2.0, w: icon, h: icon }, r, col);
        let mark_c = if active { accent } else { faint(0x88) };
        if spec.dot_only {
            p.circle(x + icon / 2.0, dock.y + dock.h - 2.6, if active { 1.5 } else { 1.1 }, mark_c);
        } else {
            let pw = if active { 7.0 } else { 3.5 };
            p.round_rect(RectF { x: x + (icon - pw) / 2.0, y: dock.y + dock.h - 3.0, w: pw, h: 1.6 }, 0.8, mark_c);
        }
        x += icon + gap;
    }
    p.round_rect(RectF { x: x + 1.0, y: dock.y + 6.0, w: 0.8, h: dock.h - 12.0 }, 0.4, faint(0x40));
    draw_mini_status(p, dock, x + 5.0, style, spec);
}

fn draw_mini_status(p: &mut Painter, dock: RectF, mut x: f32, style: BarStyle, spec: crate::config::BarStyleSpec) {
    let rem = (dock.x + dock.w - 6.0 - x).max(16.0);
    let cap_h = dock.h - 8.0;
    let cy = dock.y + 4.0;
    let clk_w = if style == BarStyle::Win11 || style == BarStyle::Capsules { (rem * 0.36).max(14.0) } else { 14.0 };
    let stat_w = (rem - clk_w - if style == BarStyle::MacOs { 2.0 } else { 4.0 }).max(14.0);
    let rad = if spec.capsule_round { cap_h / 2.0 } else { 4.0 };
    p.round_rect(RectF { x, y: cy, w: stat_w, h: cap_h }, rad, faint(spec.capsule_fill));
    p.round_rect_stroke(RectF { x, y: cy, w: stat_w, h: cap_h }, rad, 0.8, faint(spec.capsule_stroke));
    let dots = 3;
    for k in 0..dots {
        let dx = x + (stat_w / (dots as f32 + 1.0)) * (k as f32 + 1.0);
        p.circle(dx, dock.y + dock.h / 2.0, 1.5, faint(0xAA));
    }
    x += stat_w + 3.0;
    let cx = RectF { x, y: cy, w: clk_w.min(dock.x + dock.w - 6.0 - x).max(8.0), h: cap_h };
    if spec.clock_capsule {
        p.round_rect(cx, rad, faint(spec.capsule_fill));
        p.round_rect_stroke(cx, rad, 0.8, faint(spec.capsule_stroke));
    }
    p.round_rect(RectF { x: cx.x + 3.0, y: cy + cap_h * 0.34, w: (cx.w - 6.0).max(4.0), h: 1.8 }, 0.9, faint(0xCC));
    p.round_rect(RectF { x: cx.x + 4.0, y: cy + cap_h * 0.58, w: (cx.w - 8.0).max(3.0), h: 1.4 }, 0.7, faint(0x78));
}

fn draw_caption(p: &mut Painter, card: RectF, label: &str, active: bool) {
    let st = TextStyle {
        size: 12.0,
        weight: if active { 600 } else { 400 },
        color: if active { WHITE } else { faint(0xC8) },
        align: Align::Center,
        ..TextStyle::default()
    };
    p.text(label, RectF { x: card.x + 6.0, y: card.y + card.h - LABEL_H - 2.0, w: card.w - 12.0, h: LABEL_H }, &st);
}
