//! Direct2D rendering for the Desktop Sticky Paper card and Golden Trophy completion morph.
//! Strictly uses Direct2D vector geometry and Segoe MDL2/Fluent icons (zero emojis).

use std::f32::consts::PI;

use windows::Foundation::Numerics::Vector2;

use super::{Priority, Todo, overdue};
use crate::calendar::remind::when_text;
use crate::config::{Backdrop, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const PAPER_W: f32 = 276.0;
pub const PAPER_MIN_H: f32 = 166.0;
pub const PAPER_MAX_H: f32 = 360.0;

const GOLD: Rgba = Rgba(0xFB, 0xBF, 0x24, 0xFF);
const GOLD_DEEP: Rgba = Rgba(0xD9, 0x77, 0x06, 0xFF);
const GOLD_SHINE: Rgba = Rgba(0xFE, 0xF3, 0xC7, 0xFF);
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

fn paper_size(items: &[&Todo], celebrate: bool) -> (f32, f32) {
    if celebrate {
        return (PAPER_W, 198.0);
    }
    let mut h = 50.0;
    for t in items.iter().take(4) {
        h += 28.0 + if t.due.is_some() || !t.tags.is_empty() { 14.0 } else { 0.0 };
        h += (t.subtasks.len().min(4) as f32) * 20.0 + 6.0;
    }
    (PAPER_W, h.clamp(PAPER_MIN_H, PAPER_MAX_H))
}

pub fn sticky_dimensions(items: &[Todo], celebrate: bool) -> (f32, f32) {
    let pinned: Vec<&Todo> = items.iter().filter(|t| !t.done && t.pinned_paper).collect();
    paper_size(&pinned, celebrate)
}

fn draw_paper_chrome(p: &mut Painter, r: RectF, theme: &Theme, accent: Rgba) {
    let dark = theme.text.0 > 128;
    let fill = if theme.backdrop == Backdrop::Solid {
        theme.tint
    } else if dark {
        Rgba(0x1E, 0x21, 0x2A, 0xDF)
    } else {
        Rgba(0xFE, 0xFA, 0xEE, 0xEA)
    };
    p.round_rect(r, 14.0, fill);
    // Warm ruled lines on paper body.
    let line_c = if dark { Rgba(0xFF, 0xFF, 0xFF, 0x10) } else { Rgba(0x6B, 0x5B, 0x3E, 0x18) };
    let mut y = r.y + 42.0;
    while y < r.y + r.h - 14.0 {
        p.line(Vector2 { x: r.x + 12.0, y }, Vector2 { x: r.x + r.w - 12.0, y }, 0.8, line_c);
        y += 22.0;
    }
    // Top tape/priority strip & subtle dog-ear folded bottom-right corner.
    let tape = RectF { x: r.x + r.w * 0.5 - 32.0, y: r.y + 4.0, w: 64.0, h: 4.5 };
    p.round_rect(tape, 2.2, accent);
    let ear = 16.0;
    let (x1, y1) = (r.x + r.w, r.y + r.h);
    let fold = [
        Vector2 { x: x1 - ear, y: y1 },
        Vector2 { x: x1 - ear, y: y1 - ear },
        Vector2 { x: x1, y: y1 - ear },
    ];
    p.fill_polygon(&fold, Rgba(accent.0, accent.1, accent.2, 0x55));
    p.round_rect_stroke(r, 14.0, 1.0, Rgba(0xFF, 0xFF, 0xFF, if dark { 0x2C } else { 0x60 }));
}

/// Draws a crisp golden Direct2D vector trophy cup with handles, star crest, stem, base, and sparkle rays.
pub fn draw_trophy_vector(p: &mut Painter, cx: f32, cy: f32, s: f32, phase: f32) {
    let pulse = 1.0 + 0.08 * (phase * PI * 2.0).sin();
    p.glow(cx, cy, 46.0 * s * pulse, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x48));

    // Sparkle rays around the cup (pure vector strokes + small circles).
    for k in 0..8 {
        let ang = k as f32 * PI / 4.0 + phase * 0.7;
        let r0 = 26.0 * s;
        let r1 = (33.0 + 4.0 * ((phase * 4.0 + k as f32).sin())) * s;
        let a = Vector2 { x: cx + r0 * ang.cos(), y: cy + r0 * ang.sin() };
        let b = Vector2 { x: cx + r1 * ang.cos(), y: cy + r1 * ang.sin() };
        p.line(a, b, 1.6 * s, Rgba(GOLD_SHINE.0, GOLD_SHINE.1, GOLD_SHINE.2, 0xB8));
    }

    // Left & right handles.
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

    // Main trophy bowl.
    let cup = [
        Vector2 { x: cx - 14.0 * s, y: cy - 18.0 * s },
        Vector2 { x: cx + 14.0 * s, y: cy - 18.0 * s },
        Vector2 { x: cx + 10.0 * s, y: cy + 2.0 * s },
        Vector2 { x: cx + 4.0 * s, y: cy + 9.0 * s },
        Vector2 { x: cx - 4.0 * s, y: cy + 9.0 * s },
        Vector2 { x: cx - 10.0 * s, y: cy + 2.0 * s },
    ];
    p.fill_gradient_polygon(&cup, Vector2 { x: cx - 12.0 * s, y: cy - 18.0 * s }, Vector2 { x: cx + 12.0 * s, y: cy + 9.0 * s }, &[(0.0, GOLD_SHINE), (0.45, GOLD), (1.0, GOLD_DEEP)]);
    p.stroke(&cup, 1.0 * s, Rgba(0xFF, 0xFF, 0xFF, 0x80));

    // Rim highlight + stem + stepped base.
    p.line(Vector2 { x: cx - 15.0 * s, y: cy - 18.0 * s }, Vector2 { x: cx + 15.0 * s, y: cy - 18.0 * s }, 2.6 * s, GOLD_SHINE);
    p.fill_rect(RectF { x: cx - 3.0 * s, y: cy + 9.0 * s, w: 6.0 * s, h: 10.0 * s }, GOLD_DEEP);
    p.round_rect(RectF { x: cx - 10.0 * s, y: cy + 18.0 * s, w: 20.0 * s, h: 5.0 * s }, 2.0 * s, GOLD);
    p.round_rect(RectF { x: cx - 13.0 * s, y: cy + 22.0 * s, w: 26.0 * s, h: 5.0 * s }, 2.5 * s, GOLD_DEEP);
    // MDL2 star emblem centered on cup.
    p.icon('\u{E735}', RectF { x: cx - 8.0 * s, y: cy - 13.0 * s, w: 16.0 * s, h: 16.0 * s }, 10.5 * s, GOLD_SHINE);
}

pub fn draw_sticky_paper(
    p: &mut Painter,
    area: RectF,
    items: &[Todo],
    now: i64,
    celebrating: Option<(&str, f32)>,
    hits: &mut Vec<HitRegion>,
) -> Vec<(RectF, Action)> {
    let theme = p.theme.clone();
    let mut local_hits = Vec::new();
    let pinned: Vec<&Todo> = items.iter().filter(|t| !t.done && t.pinned_paper).collect();
    let accent = if celebrating.is_some() {
        GOLD
    } else {
        pinned.first().and_then(|t| t.priority.color()).unwrap_or(theme.accent)
    };
    draw_paper_chrome(p, area, &theme, accent);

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
        local_hits.push((area, Action::Todo(super::panel::TodoAction::CloseSticky)));
        hits.push(HitRegion { rect: btn, action: Action::Todo(super::panel::TodoAction::CloseSticky), drag: false });
        return local_hits;
    }

    // Header strip (`Pin icon` + title + `Close to Pill`).
    let head = RectF { x: area.x + 12.0, y: area.y + 12.0, w: area.w - 24.0, h: 24.0 };
    p.icon('\u{E718}', RectF { w: 16.0, ..head }, 12.0, accent);
    p.text(
        &trf("Pinned Todo ({})", &[&pinned.len()]),
        RectF { x: head.x + 20.0, w: head.w - 48.0, ..head },
        &TextStyle { size: 11.5, weight: 700, color: theme.subtext, ..TextStyle::default() },
    );
    let cls = RectF { x: head.x + head.w - 24.0, w: 24.0, ..head };
    p.icon('\u{E711}', cls, 10.5, theme.subtext);
    local_hits.push((cls, Action::Todo(super::panel::TodoAction::CloseSticky)));
    hits.push(HitRegion { rect: cls, action: Action::Todo(super::panel::TodoAction::CloseSticky), drag: false });

    let mut y = head.y + 30.0;
    for t in pinned.iter().take(4) {
        let tick = RectF { x: area.x + 10.0, y, w: 26.0, h: 24.0 };
        p.icon('\u{E739}', tick, 14.0, t.priority.color().unwrap_or(theme.accent));
        p.text(&t.text, RectF { x: area.x + 38.0, y, w: area.w - 50.0, h: 24.0 }, &TextStyle { size: 13.0, weight: 600, color: theme.text, ellipsis: true, ..TextStyle::default() });
        let row_hit = RectF { x: area.x + 8.0, y, w: area.w - 18.0, h: 24.0 };
        let act = Action::Todo(super::panel::TodoAction::ToggleId(t.id));
        local_hits.push((row_hit, act.clone()));
        hits.push(HitRegion { rect: row_hit, action: act, drag: false });
        y += 24.0;

        if t.due.is_some() || t.priority != Priority::None {
            let meta = match t.due {
                Some(at) => when_text(at, now),
                None => tr(t.priority.label()).into(),
            };
            let mc = if overdue(t, now) { DANGER } else { theme.subtext };
            p.icon('\u{E823}', RectF { x: area.x + 38.0, y: y - 1.0, w: 12.0, h: 14.0 }, 9.5, mc);
            p.text(&meta, RectF { x: area.x + 52.0, y: y - 1.0, w: area.w - 64.0, h: 14.0 }, &TextStyle { size: 10.5, color: mc, ..TextStyle::default() });
            y += 14.0;
        }
        for (si, sub) in t.subtasks.iter().take(4).enumerate() {
            let sr = RectF { x: area.x + 28.0, y, w: area.w - 40.0, h: 20.0 };
            p.icon(if sub.done { '\u{E73A}' } else { '\u{E739}' }, RectF { w: 20.0, ..sr }, 11.0, if sub.done { theme.accent } else { theme.subtext });
            p.text(&sub.text, RectF { x: sr.x + 22.0, w: sr.w - 22.0, ..sr }, &TextStyle { size: 11.5, color: if sub.done { theme.subtext } else { theme.text }, ellipsis: true, ..TextStyle::default() });
            let sa = Action::Todo(super::panel::TodoAction::ToggleSub(t.id, si));
            local_hits.push((sr, sa.clone()));
            hits.push(HitRegion { rect: sr, action: sa, drag: false });
            y += 20.0;
        }
        y += 6.0;
    }
    local_hits
}
