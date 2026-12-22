//! Sub-renderers for the upgraded Todo tab: compose strip, filters, rich rows, and subtask drawer.

use super::panel::TodoAction;
use super::store::{TodoFilter, TodoStore};
use super::{Priority, RepeatRule, Todo, overdue, parse_rich};
use crate::calendar::remind::when_text;
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const ROW_H: f32 = 30.0;
pub const ROW_GAP: f32 = 2.0;
pub const SUB_H: f32 = 22.0;
pub const DRAWER_HEAD_H: f32 = 26.0;
const BOX_W: f32 = 28.0;
const ACT_W: f32 = 24.0;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

pub fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn draw_compose(
    p: &mut Painter,
    r: RectF,
    now: i64,
    field: &Field,
    pin_new: bool,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    p.round_rect(r, r.h / 2.0, faint(theme.text, if field.active() { 0x2A } else { 0x17 }));
    p.icon('\u{E710}', RectF { x: r.x + 10.0, w: 14.0, ..r }, 10.0, theme.accent);
    let pin_r = RectF { x: r.x + r.w - 30.0, y: r.y + 3.0, w: 26.0, h: r.h - 6.0 };
    if pin_new {
        p.round_rect(pin_r, pin_r.h / 2.0, faint(theme.accent, 0x38));
    }
    p.icon('\u{E718}', pin_r, 11.5, if pin_new { theme.accent } else { theme.subtext });

    let preview = field.active().then(|| parse_rich(&field.text, now)).flatten().map(|pt| {
        let mut parts = Vec::new();
        if pt.priority != Priority::None { parts.push(tr(pt.priority.label()).to_string()); }
        if pt.repeat != RepeatRule::None { parts.push(tr(pt.repeat.label()).to_string()); }
        if let Some(at) = pt.due { parts.push(when_text(at, now)); }
        parts.join(" · ")
    }).filter(|s| !s.is_empty());

    let st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
    let pw = preview.as_ref().map_or(0.0, |s| (p.text_width(s, &st).ceil() + 10.0).min(165.0));
    field.draw(p, RectF { x: r.x + 30.0, w: (pin_r.x - r.x - 34.0 - pw).max(80.0), ..r }, tr("Add task, e.g. Pay rent friday !high #home"), 12.5);
    if let Some(s) = &preview {
        p.text(s, RectF { x: pin_r.x - pw - 4.0, w: pw, ..r }, &st);
    }
    hits.push(HitRegion { rect: RectF { w: pin_r.x - r.x, ..r }, action: Action::Todo(TodoAction::Write), drag: false });
    hits.push(HitRegion { rect: pin_r, action: Action::Todo(TodoAction::TogglePinNew), drag: false });
}

#[allow(clippy::too_many_arguments)]
pub fn draw_filters(
    p: &mut Painter,
    r: RectF,
    store: &TodoStore,
    now: i64,
    searching: bool,
    search_field: &Field,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let s_btn = RectF { x: r.x + r.w - 26.0, w: 26.0, ..r };
    if searching {
        p.round_rect(s_btn, r.h / 2.0, faint(theme.accent, 0x33));
        let box_r = RectF { w: s_btn.x - r.x - 6.0, ..r };
        p.round_rect(box_r, box_r.h / 2.0, faint(theme.text, 0x1A));
        search_field.draw(p, RectF { x: box_r.x + 12.0, w: box_r.w - 20.0, ..box_r }, tr("Search tasks or #tag…"), 11.5);
        hits.push(HitRegion { rect: box_r, action: Action::Todo(TodoAction::FocusSearch), drag: false });
    } else {
        let od = store.overdue_count(now);
        let mut pills: Vec<(TodoFilter, String)> = vec![
            (TodoFilter::All, tr("All").into()),
            (TodoFilter::Today, tr("Today").into()),
            (TodoFilter::Overdue, if od > 0 { format!("{} ({od})", tr("Overdue")) } else { tr("Overdue").into() }),
            (TodoFilter::High, tr("High").into()),
        ];
        for tag in store.all_tags().into_iter().take(2) {
            pills.push((TodoFilter::Tag(tag.clone()), format!("#{tag}")));
        }
        let mut x = r.x;
        let limit = s_btn.x - 4.0;
        let st = TextStyle { size: 11.0, weight: 600, align: Align::Center, ..TextStyle::default() };
        for (filt, label) in pills {
            let w = (p.text_width(&label, &st).ceil() + 18.0).max(42.0);
            if x + w > limit { break; }
            let pr = RectF { x, w, ..r };
            let active = store.filter == filt;
            p.round_rect(pr, pr.h / 2.0, faint(if active { theme.accent } else { theme.text }, if active { 0x3A } else { 0x12 }));
            p.text(&label, pr, &TextStyle { color: if active { theme.text } else { theme.subtext }, ..st });
            hits.push(HitRegion { rect: pr, action: Action::Todo(TodoAction::SetFilter(filt)), drag: false });
            x += w + 5.0;
        }
    }
    p.icon('\u{E721}', s_btn, 11.0, if searching { theme.accent } else { theme.subtext });
    hits.push(HitRegion { rect: s_btn, action: Action::Todo(TodoAction::ToggleSearch), drag: false });
}

pub fn row_height(t: &Todo, expanded: bool) -> f32 {
    if !expanded { return ROW_H; }
    ROW_H + DRAWER_HEAD_H + (t.subtasks.len() as f32 * SUB_H) + SUB_H + 6.0
}

#[allow(clippy::too_many_arguments)]
pub fn draw_task_row(
    p: &mut Painter,
    row: RectF,
    seen: RectF,
    t: &Todo,
    now: i64,
    expanded: bool,
    rename_field: Option<&Field>,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let head = RectF { h: ROW_H, ..row };
    let clip = |r: RectF| {
        let top = r.y.max(seen.y);
        let bot = (r.y + r.h).min(seen.y + seen.h);
        RectF { y: top, h: (bot - top).max(0.0), ..r }
    };
    if let Some(pc) = t.priority.color().filter(|_| !t.done) {
        p.round_rect(RectF { x: head.x + 2.0, y: head.y + 6.0, w: 3.0, h: head.h - 12.0 }, 1.5, pc);
    }
    let tick = RectF { x: head.x + 4.0, w: BOX_W, ..head };
    p.icon(if t.done { '\u{E73A}' } else { '\u{E739}' }, tick, 14.0, if t.done { theme.accent } else { theme.text });

    let del = RectF { x: head.x + head.w - ACT_W, w: ACT_W, ..head };
    let exp = RectF { x: del.x - ACT_W, w: ACT_W, ..head };
    let pin = RectF { x: exp.x - ACT_W, w: ACT_W, ..head };
    p.icon('\u{E711}', del, 9.5, theme.subtext);
    p.icon(if expanded { '\u{E70E}' } else { '\u{E70D}' }, exp, 9.5, if expanded { theme.accent } else { theme.subtext });
    p.icon('\u{E718}', pin, 10.5, if t.pinned_paper && !t.done { theme.accent } else { theme.subtext });

    let late = overdue(t, now);
    let mut right_x = pin.x - 4.0;
    if let Some(at) = t.due.filter(|_| !t.done) {
        let d_str = when_text(at, now);
        let dst = TextStyle { size: 11.0, color: if late { DANGER } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
        let dw = (p.text_width(&d_str, &dst).ceil() + 6.0).min(120.0);
        p.text(&d_str, RectF { x: right_x - dw, w: dw, ..head }, &dst);
        right_x -= dw + 4.0;
    }
    if !t.subtasks.is_empty() {
        let done_s = t.subtasks.iter().filter(|s| s.done).count();
        let frac = format!("{done_s}/{}", t.subtasks.len());
        let fst = TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        let fw = p.text_width(&frac, &fst).ceil() + 10.0;
        let fr = RectF { x: right_x - fw, y: head.y + 6.0, w: fw, h: head.h - 12.0 };
        p.round_rect(fr, fr.h / 2.0, faint(theme.text, 0x16));
        p.text(&frac, fr, &fst);
        right_x -= fw + 4.0;
    }
    if let Some(tg) = t.tags.first() {
        let lbl = format!("#{tg}");
        let tst = TextStyle { size: 10.5, color: theme.accent, align: Align::Center, ..TextStyle::default() };
        let tw = (p.text_width(&lbl, &tst).ceil() + 10.0).min(68.0);
        let tr_r = RectF { x: right_x - tw, y: head.y + 6.0, w: tw, h: head.h - 12.0 };
        p.round_rect(tr_r, tr_r.h / 2.0, faint(theme.accent, 0x24));
        p.text(&lbl, tr_r, &tst);
        right_x -= tw + 4.0;
    }

    let text_x = tick.x + tick.w + 2.0;
    let text_w = (right_x - text_x).max(40.0);
    if let Some(rf) = rename_field {
        let rr = RectF { x: text_x, y: head.y + 3.0, w: text_w, h: head.h - 6.0 };
        p.round_rect(rr, 6.0, faint(theme.text, 0x22));
        rf.draw(p, RectF { x: rr.x + 6.0, w: rr.w - 12.0, ..rr }, tr("Task title"), 12.5);
    } else {
        p.text(&t.text, RectF { x: text_x, w: text_w, ..head }, &TextStyle { size: 12.5, color: if t.done { theme.subtext } else { theme.text }, ellipsis: true, ..TextStyle::default() });
    }
    hits.push(HitRegion { rect: clip(RectF { x: head.x, w: pin.x - head.x, ..head }), action: Action::Todo(TodoAction::ToggleId(t.id)), drag: false });
    hits.push(HitRegion { rect: clip(pin), action: Action::Todo(TodoAction::PinPaper(t.id)), drag: false });
    hits.push(HitRegion { rect: clip(exp), action: Action::Todo(TodoAction::Expand(t.id)), drag: false });
    hits.push(HitRegion { rect: clip(del), action: Action::Todo(TodoAction::RemoveId(t.id)), drag: false });
}

pub fn draw_drawer(
    p: &mut Painter,
    row: RectF,
    seen: RectF,
    t: &Todo,
    sub_field: &Field,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let clip = |r: RectF| {
        let top = r.y.max(seen.y);
        let bot = (r.y + r.h).min(seen.y + seen.h);
        RectF { y: top, h: (bot - top).max(0.0), ..r }
    };
    let box_r = RectF { x: row.x + 28.0, y: row.y + ROW_H, w: row.w - 34.0, h: row.h - ROW_H - 4.0 };
    p.round_rect(box_r, 8.0, faint(theme.text, 0x0E));

    let bar = RectF { x: box_r.x + 8.0, y: box_r.y + 3.0, w: box_r.w - 16.0, h: DRAWER_HEAD_H - 6.0 };
    let chips: [(String, TodoAction); 6] = [
        (tr(t.priority.label()).into(), TodoAction::CyclePriority(t.id)),
        (tr(t.repeat.label()).into(), TodoAction::CycleRepeat(t.id)),
        ("+15m".into(), TodoAction::QuickDue(t.id, 0)),
        ("+1h".into(), TodoAction::QuickDue(t.id, 1)),
        (tr("Tomorrow").into(), TodoAction::QuickDue(t.id, 2)),
        (tr("Rename").into(), TodoAction::StartRename(t.id)),
    ];
    let mut cx = bar.x;
    let st = TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    for (lbl, act) in chips {
        let w = (p.text_width(&lbl, &st).ceil() + 12.0).max(38.0);
        if cx + w > bar.x + bar.w { break; }
        let cr = RectF { x: cx, w, ..bar };
        p.round_rect(cr, cr.h / 2.0, faint(theme.text, 0x16));
        p.text(&lbl, cr, &st);
        hits.push(HitRegion { rect: clip(cr), action: Action::Todo(act), drag: false });
        cx += w + 4.0;
    }

    let mut sy = box_r.y + DRAWER_HEAD_H;
    for (si, sub) in t.subtasks.iter().enumerate() {
        let sr = RectF { x: box_r.x + 8.0, y: sy, w: box_r.w - 16.0, h: SUB_H };
        p.icon(if sub.done { '\u{E73A}' } else { '\u{E739}' }, RectF { w: 20.0, ..sr }, 11.0, if sub.done { theme.accent } else { theme.subtext });
        p.text(&sub.text, RectF { x: sr.x + 22.0, w: sr.w - 24.0, ..sr }, &TextStyle { size: 11.5, color: if sub.done { theme.subtext } else { theme.text }, ellipsis: true, ..TextStyle::default() });
        hits.push(HitRegion { rect: clip(sr), action: Action::Todo(TodoAction::ToggleSub(t.id, si)), drag: false });
        sy += SUB_H;
    }
    let add_r = RectF { x: box_r.x + 8.0, y: sy + 1.0, w: box_r.w - 16.0, h: SUB_H - 2.0 };
    p.round_rect(add_r, 6.0, faint(theme.text, if sub_field.active() { 0x1E } else { 0x10 }));
    sub_field.draw(p, RectF { x: add_r.x + 8.0, w: add_r.w - 16.0, ..add_r }, tr("Add subtask + Enter"), 11.0);
    hits.push(HitRegion { rect: clip(add_r), action: Action::Todo(TodoAction::WriteSubtask(t.id)), drag: false });
}
