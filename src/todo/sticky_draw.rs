//! Direct2D rendering for individual Desktop Sticky Paper cards, opacity slider, and Golden Trophy morph.
//! Strictly uses Direct2D vector geometry and Segoe MDL2/Fluent icons (zero emojis).

use std::f32::consts::PI;

use windows::Foundation::Numerics::Vector2;

use super::sticky_layout::opacity_ratio;
use super::{Priority, Todo, overdue};
use crate::calendar::remind::when_text;
use crate::config::{Backdrop, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const PAPER_W: f32 = 276.0;
pub const CARD_MIN_H: f32 = 126.0;
pub const CARD_MAX_H: f32 = 264.0;

const GOLD: Rgba = Rgba(0xFB, 0xBF, 0x24, 0xFF);
const GOLD_DEEP: Rgba = Rgba(0xD9, 0x77, 0x06, 0xFF);
const GOLD_SHINE: Rgba = Rgba(0xFE, 0xF3, 0xC7, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum CardAction {
    Close,
    ToggleDone(u64),
    ToggleSub(u64, usize),
    OpacityMinus,
    OpacityPlus,
    OpacitySlider(RectF),
}

fn with_op(c: Rgba, op: f32) -> Rgba {
    Rgba(c.0, c.1, c.2, (c.3 as f32 * op.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8)
}

fn has_meta(todo: &Todo) -> bool {
    todo.due.is_some() || todo.priority != Priority::None || !todo.tags.is_empty()
}

pub fn card_dimensions(todo: &Todo, celebrate: bool) -> (f32, f32) {
    if celebrate {
        return (PAPER_W, 198.0);
    }
    let mut h = 38.0 + 28.0; // header + title row
    if has_meta(todo) {
        h += 18.0;
    }
    h += (todo.subtasks.len().min(4) as f32) * 20.0;
    h += 34.0; // footer opacity bar + bottom breathing room
    (PAPER_W, h.clamp(CARD_MIN_H, CARD_MAX_H))
}

fn draw_paper_chrome(p: &mut Painter, r: RectF, theme: &Theme, accent: Rgba, op: f32, dragging: bool) {
    let dark = theme.text.0 > 128;
    let base_fill = if theme.backdrop == Backdrop::Solid {
        theme.tint
    } else if dark {
        Rgba(0x1E, 0x21, 0x2A, 0xF0)
    } else {
        Rgba(0xFE, 0xFA, 0xEE, 0xF5)
    };
    p.round_rect(r, 14.0, with_op(base_fill, op));

    // Warm ruled lines on paper body.
    let line_c = with_op(
        if dark { Rgba(0xFF, 0xFF, 0xFF, 0x10) } else { Rgba(0x6B, 0x5B, 0x3E, 0x18) },
        op,
    );
    let mut y = r.y + 42.0;
    while y < r.y + r.h - 28.0 {
        p.line(Vector2 { x: r.x + 12.0, y }, Vector2 { x: r.x + r.w - 12.0, y }, 0.8, line_c);
        y += 22.0;
    }

    // Top tape/priority strip & subtle dog-ear folded bottom-right corner.
    let tape = RectF { x: r.x + r.w * 0.5 - 32.0, y: r.y + 4.0, w: 64.0, h: 4.5 };
    p.round_rect(tape, 2.2, with_op(accent, 0.4 + 0.6 * op));
    let ear = 14.0;
    let (x1, y1) = (r.x + r.w, r.y + r.h);
    let fold = [
        Vector2 { x: x1 - ear, y: y1 },
        Vector2 { x: x1 - ear, y: y1 - ear },
        Vector2 { x: x1, y: y1 - ear },
    ];
    p.fill_polygon(&fold, with_op(Rgba(accent.0, accent.1, accent.2, 0x55), op));

    let border_c = if dragging {
        accent
    } else {
        with_op(Rgba(0xFF, 0xFF, 0xFF, if dark { 0x30 } else { 0x68 }), 0.6 + 0.4 * op)
    };
    p.round_rect_stroke(r, 14.0, if dragging { 1.6 } else { 1.0 }, border_c);
}

/// Draws a crisp golden Direct2D vector trophy cup with handles, star crest, stem, base, and sparkle rays.
pub fn draw_trophy_vector(p: &mut Painter, cx: f32, cy: f32, s: f32, phase: f32) {
    let pulse = 1.0 + 0.08 * (phase * PI * 2.0).sin();
    p.glow(cx, cy, 46.0 * s * pulse, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x48));

    for k in 0..8 {
        let ang = k as f32 * PI / 4.0 + phase * 0.7;
        let r0 = 26.0 * s;
        let r1 = (33.0 + 4.0 * ((phase * 4.0 + k as f32).sin())) * s;
        let a = Vector2 { x: cx + r0 * ang.cos(), y: cy + r0 * ang.sin() };
        let b = Vector2 { x: cx + r1 * ang.cos(), y: cy + r1 * ang.sin() };
        p.line(a, b, 1.6 * s, Rgba(GOLD_SHINE.0, GOLD_SHINE.1, GOLD_SHINE.2, 0xB8));
    }

    let lh = [
        Vector2 { x: cx - 12.0 * s, y: cy - 14.0 * s },
        Vector2 { x: cx - 22.0 * s, y: cy - 14.0 * s },
        Vector2 { x: cx - 22.0 * s, y: cy - 2.0 * s },
        Vector2 { x: cx - 10.0 * s, y: cy + 2.0 * s },
    ];
    let rh = [
        Vector2 { x: cx + 12.0 * s, y: cy - 14.0 * s },
        Vector2 { x: cx + 22.0 * s, y: cy - 14.0 * s },
        Vector2 { x: cx + 22.0 * s, y: cy - 2.0 * s },
        Vector2 { x: cx + 10.0 * s, y: cy + 2.0 * s },
    ];
    p.stroke(&lh, 2.4 * s, GOLD);
    p.stroke(&rh, 2.4 * s, GOLD);

    let cup = [
        Vector2 { x: cx - 14.0 * s, y: cy - 18.0 * s },
        Vector2 { x: cx + 14.0 * s, y: cy - 18.0 * s },
        Vector2 { x: cx + 10.0 * s, y: cy + 2.0 * s },
        Vector2 { x: cx + 4.0 * s, y: cy + 9.0 * s },
        Vector2 { x: cx - 4.0 * s, y: cy + 9.0 * s },
        Vector2 { x: cx - 10.0 * s, y: cy + 2.0 * s },
    ];
    p.fill_gradient_polygon(
        &cup,
        Vector2 { x: cx - 12.0 * s, y: cy - 18.0 * s },
        Vector2 { x: cx + 12.0 * s, y: cy + 9.0 * s },
        &[(0.0, GOLD_SHINE), (0.45, GOLD), (1.0, GOLD_DEEP)],
    );
    p.stroke(&cup, 1.0 * s, Rgba(0xFF, 0xFF, 0xFF, 0x80));

    p.line(Vector2 { x: cx - 15.0 * s, y: cy - 18.0 * s }, Vector2 { x: cx + 15.0 * s, y: cy - 18.0 * s }, 2.6 * s, GOLD_SHINE);
    p.fill_rect(RectF { x: cx - 3.0 * s, y: cy + 9.0 * s, w: 6.0 * s, h: 10.0 * s }, GOLD_DEEP);
    p.round_rect(RectF { x: cx - 10.0 * s, y: cy + 18.0 * s, w: 20.0 * s, h: 5.0 * s }, 2.0 * s, GOLD);
    p.round_rect(RectF { x: cx - 13.0 * s, y: cy + 22.0 * s, w: 26.0 * s, h: 5.0 * s }, 2.5 * s, GOLD_DEEP);
    p.icon('\u{E735}', RectF { x: cx - 8.0 * s, y: cy - 13.0 * s, w: 16.0 * s, h: 16.0 * s }, 10.5 * s, GOLD_SHINE);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sticky_card(
    p: &mut Painter,
    area: RectF,
    todo: &Todo,
    card_idx: usize,
    total_cards: usize,
    opacity: u8,
    now: i64,
    celebrating: Option<(&str, f32)>,
    dragging: bool,
) -> Vec<(RectF, CardAction)> {
    let theme = p.theme.clone();
    let op = opacity.clamp(45, 100) as f32 / 100.0;
    let txt_op = 0.72 + 0.28 * op;
    let mut hits = Vec::new();
    let accent = if celebrating.is_some() {
        GOLD
    } else {
        todo.priority.color().unwrap_or(theme.accent)
    };
    draw_paper_chrome(p, area, &theme, accent, if celebrating.is_some() { op.max(0.9) } else { op }, dragging);

    if let Some((title, phase)) = celebrating {
        let cx = area.x + area.w * 0.5;
        let cy = area.y + 72.0;
        draw_trophy_vector(p, cx, cy, 1.18, phase);
        p.text(
            tr("Well done, Chief!"),
            RectF { x: area.x + 14.0, y: area.y + 114.0, w: area.w - 28.0, h: 24.0 },
            &TextStyle { size: 16.0, weight: 700, color: GOLD_SHINE, align: Align::Center, ..TextStyle::default() },
        );
        p.text(
            title,
            RectF { x: area.x + 16.0, y: area.y + 140.0, w: area.w - 32.0, h: 20.0 },
            &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ellipsis: true, ..TextStyle::default() },
        );
        let btn = RectF { x: cx - 54.0, y: area.y + 164.0, w: 108.0, h: 24.0 };
        p.round_rect(btn, 12.0, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x33));
        p.text(tr("Celebrate"), btn, &TextStyle { size: 11.5, weight: 600, color: GOLD, align: Align::Center, ..TextStyle::default() });
        hits.push((area, CardAction::Close));
        return hits;
    }

    let text_c = with_op(theme.text, txt_op);
    let sub_c = with_op(theme.subtext, txt_op);
    let acc_c = with_op(accent, txt_op);

    // Header strip: Pin icon + title + optional snap tag + Close button.
    let head = RectF { x: area.x + 12.0, y: area.y + 12.0, w: area.w - 24.0, h: 22.0 };
    p.icon('\u{E718}', RectF { w: 16.0, ..head }, 11.5, acc_c);
    let badge = if total_cards > 1 {
        trf("Pinned {} / {}", &[&(card_idx + 1), &total_cards])
    } else {
        tr("Pinned Todo").into()
    };
    p.text(
        &badge,
        RectF { x: head.x + 20.0, w: head.w - 92.0, ..head },
        &TextStyle { size: 11.0, weight: 700, color: sub_c, ..TextStyle::default() },
    );
    if dragging {
        let snap_r = RectF { x: head.x + head.w - 72.0, y: head.y + 2.0, w: 46.0, h: 18.0 };
        p.round_rect(snap_r, 9.0, Rgba(accent.0, accent.1, accent.2, 0x36));
        p.text(
            tr("Snap"),
            snap_r,
            &TextStyle { size: 9.5, weight: 700, color: text_c, align: Align::Center, ..TextStyle::default() },
        );
    }
    let cls = RectF { x: head.x + head.w - 22.0, w: 22.0, ..head };
    p.icon('\u{E711}', cls, 10.0, sub_c);
    hits.push((cls, CardAction::Close));

    // Main todo row.
    let mut y = head.y + 28.0;
    let tick = RectF { x: area.x + 10.0, y, w: 26.0, h: 24.0 };
    p.icon('\u{E739}', tick, 14.5, acc_c);
    p.text(
        &todo.text,
        RectF { x: area.x + 38.0, y, w: area.w - 50.0, h: 24.0 },
        &TextStyle { size: 13.0, weight: 600, color: text_c, ellipsis: true, ..TextStyle::default() },
    );
    hits.push((RectF { x: area.x + 8.0, y, w: area.w - 18.0, h: 24.0 }, CardAction::ToggleDone(todo.id)));
    y += 26.0;

    // Optional metadata row (due time / priority / tags).
    if has_meta(todo) {
        let mut parts: Vec<String> = Vec::new();
        if let Some(at) = todo.due {
            parts.push(when_text(at, now));
        }
        if todo.priority != Priority::None {
            parts.push(tr(todo.priority.label()).into());
        }
        if let Some(tag) = todo.tags.first() {
            parts.push(format!("#{tag}"));
        }
        let mc = if overdue(todo, now) { with_op(DANGER, txt_op) } else { sub_c };
        p.icon('\u{E823}', RectF { x: area.x + 38.0, y: y - 1.0, w: 12.0, h: 16.0 }, 9.5, mc);
        p.text(
            &parts.join(" · "),
            RectF { x: area.x + 52.0, y: y - 1.0, w: area.w - 64.0, h: 16.0 },
            &TextStyle { size: 10.5, color: mc, ellipsis: true, ..TextStyle::default() },
        );
        y += 18.0;
    }

    // Subtasks (up to 4).
    for (si, sub) in todo.subtasks.iter().take(4).enumerate() {
        let sr = RectF { x: area.x + 28.0, y, w: area.w - 40.0, h: 20.0 };
        p.icon(
            if sub.done { '\u{E73A}' } else { '\u{E739}' },
            RectF { w: 20.0, ..sr },
            11.0,
            if sub.done { acc_c } else { sub_c },
        );
        p.text(
            &sub.text,
            RectF { x: sr.x + 22.0, w: sr.w - 22.0, ..sr },
            &TextStyle { size: 11.5, color: if sub.done { sub_c } else { text_c }, ellipsis: true, ..TextStyle::default() },
        );
        hits.push((sr, CardAction::ToggleSub(todo.id, si)));
        y += 20.0;
    }

    // Subtle footer opacity slider (`-` [slider bar] `+` `92%`).
    let foot = RectF { x: area.x + 12.0, y: area.y + area.h - 24.0, w: area.w - 24.0, h: 18.0 };
    let sep_c = with_op(theme.text, 0.12 * op);
    p.line(Vector2 { x: foot.x, y: foot.y - 3.0 }, Vector2 { x: foot.x + foot.w, y: foot.y - 3.0 }, 0.7, sep_c);

    let minus_r = RectF { x: foot.x, y: foot.y, w: 18.0, h: foot.h };
    let pct_r = RectF { x: foot.x + foot.w - 38.0, y: foot.y, w: 38.0, h: foot.h };
    let plus_r = RectF { x: pct_r.x - 20.0, y: foot.y, w: 18.0, h: foot.h };
    let track = RectF { x: minus_r.x + 24.0, y: foot.y + 3.0, w: (plus_r.x - minus_r.x - 30.0).max(40.0), h: 12.0 };

    p.icon('\u{E738}', minus_r, 9.0, sub_c);
    p.slider(track, opacity_ratio(opacity), acc_c);
    p.icon('\u{E710}', plus_r, 9.0, sub_c);
    p.text(
        &format!("{opacity}%"),
        pct_r,
        &TextStyle { size: 9.5, weight: 600, color: sub_c, align: Align::Right, mono: true, ..TextStyle::default() },
    );

    hits.push((minus_r, CardAction::OpacityMinus));
    hits.push((plus_r, CardAction::OpacityPlus));
    hits.push((RectF { x: track.x - 4.0, y: foot.y, w: track.w + 8.0, h: foot.h }, CardAction::OpacitySlider(track)));

    hits
}
