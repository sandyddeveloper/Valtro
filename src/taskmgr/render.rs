//! Rendering and scroll-math helpers for `TaskPanel`.

use super::calc::AppRow;
use super::endtask::{self, EndState};
use super::metrics::{HISTORY, RATE_FLOOR, fmt_mem, fmt_rate};
use super::panel::{TaskAction, TaskPanel};
use super::sampler::SystemSample;
use crate::config::{Rgba, SortBy};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const TILE_H: f32 = 58.0;
const GAP: f32 = 6.0;
const LIST_HEAD_H: f32 = 18.0;
pub(super) const ROW_H: f32 = 21.0;
const ICON: f32 = 16.0;
/// A notch of the wheel: two rows.
pub(super) const WHEEL_STEP: f32 = ROW_H * 2.0;

const C_MEM: Rgba = Rgba(0xB3, 0x8C, 0xFF, 0xFF);
const C_GPU: Rgba = Rgba(0x5C, 0xE0, 0x8A, 0xFF);
const C_DISK: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);
const C_NET: Rgba = Rgba(0x4D, 0xA6, 0xFF, 0xFF);
const C_HOT: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);
const C_DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
pub(super) const TILE_VALUE: f32 = 12.0;
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_OPEN: char = '\u{E8A7}';
const GLYPH_APP: char = '\u{ECAA}';
const GLYPH_FIND: char = '\u{E721}';
/// The search box in the list's head (DIP).
const FIND_W: f32 = 170.0;

/// The first row to draw and how far into it the list is scrolled, for a
/// scroll of `scroll` DIP (kept between 0 and the end, which is returned too).
pub fn rows_from(scroll: f32, total: usize, visible: usize) -> (usize, f32, f32) {
    let end = (total.saturating_sub(visible)) as f32 * ROW_H;
    let scroll = scroll.clamp(0.0, end);
    let first = (scroll / ROW_H) as usize;
    (first, scroll - first as f32 * ROW_H, scroll)
}

pub fn rows_that_fit(height: f32, cap: usize) -> usize {
    ((height / ROW_H).floor().max(0.0) as usize).min(cap)
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// The text size for a value `w` wide at `TILE_VALUE`, to fit into `room`.
pub(super) fn value_size(w: f32, room: f32) -> f32 {
    if w <= room { TILE_VALUE } else { TILE_VALUE * room / w }
}

struct Tile<'a> {
    label: &'a str,
    value: String,
    points: Vec<f32>,
    color: Rgba,
}

fn draw_tile(p: &mut Painter, r: RectF, t: &Tile) {
    let theme = p.theme.clone();
    p.round_rect(r, 10.0, faint(theme.text, 0x12));
    let line = RectF { x: r.x + 9.0, y: r.y + 4.0, w: r.w - 18.0, h: 16.0 };
    let label = TextStyle { size: 10.0, weight: 600, color: theme.subtext, ..TextStyle::default() };
    p.text(t.label, line, &label);
    let value = TextStyle { size: TILE_VALUE, weight: 600, color: theme.text, align: Align::Right, ..TextStyle::default() };
    let room = line.w - p.text_width(t.label, &label) - 5.0;
    let size = value_size(p.text_width(&t.value, &value), room);
    p.text(&t.value, line, &TextStyle { size, ..value });
    let spark = RectF { x: r.x + 7.0, y: r.y + 24.0, w: r.w - 14.0, h: r.h - 29.0 };
    p.area_chart(&t.points, HISTORY, spark, t.color);
}

#[allow(clippy::too_many_arguments)]
fn draw_pill(
    p: &mut Painter,
    rect: RectF,
    label: &str,
    size: f32,
    bg: Option<Rgba>,
    fg: Rgba,
    action: TaskAction,
    hits: &mut Vec<HitRegion>,
) {
    if let Some(bg) = bg {
        p.round_rect(rect, rect.h / 2.0, bg);
    }
    let st = TextStyle { size, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
    p.text(label, rect, &st);
    hits.push(HitRegion { rect, action: Action::Task(action), drag: false });
}

impl TaskPanel {
    pub(super) fn draw_measuring(&self, p: &mut Painter, area: RectF) {
        let st = TextStyle { size: 13.0, color: p.theme.subtext, align: Align::Center, ..TextStyle::default() };
        p.text(tr("Measuring…"), area, &st);
    }

    pub(super) fn draw_loaded(&mut self, p: &mut Painter, area: RectF, s: &SystemSample, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let tiles = self.tiles(s, theme.accent);
        let tw = (area.w - GAP * 4.0) / 5.0;
        for (i, t) in tiles.iter().enumerate() {
            let r = RectF { x: area.x + i as f32 * (tw + GAP), y: area.y, w: tw, h: TILE_H };
            draw_tile(p, r, t);
        }
        let head = RectF { x: area.x, y: area.y + TILE_H + GAP, w: area.w, h: LIST_HEAD_H };
        self.draw_list_head(p, head, hits);
        let top = head.y + LIST_HEAD_H + 2.0;
        if s.apps.is_empty() && !self.find.text.trim().is_empty() {
            let st = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("No app matches"), RectF { y: top, h: ROW_H * 2.0, ..area }, &st);
        }
        let n = rows_that_fit(area.y + area.h - top, s.apps.len());
        let list = RectF { x: area.x - 4.0, y: top, w: area.w + 8.0, h: n as f32 * ROW_H };
        let (first, into, scroll) = rows_from(self.scroll, s.apps.len(), n);
        self.scroll = scroll;
        crate::ui::scroll::report(list, scroll, s.apps.len() as f32 * ROW_H, false, WHEEL_STEP);
        // A row that is half scrolled out is drawn and clicked only where it shows.
        p.push_clip(list);
        for (i, row) in s.apps.iter().skip(first).take(n + 1).enumerate() {
            let r = RectF { y: top + i as f32 * ROW_H - into, h: ROW_H, ..list };
            let before = hits.len();
            self.draw_row(p, r, row, hits);
            for h in &mut hits[before..] {
                let (t, b) = (h.rect.y.max(list.y), (h.rect.y + h.rect.h).min(list.y + list.h));
                h.rect = RectF { y: t, h: (b - t).max(0.0), ..h.rect };
            }
        }
        p.pop_clip();
    }

    fn tiles(&self, s: &SystemSample, accent: Rgba) -> [Tile<'static>; 5] {
        let h = &self.hist;
        let gpu = match (s.gpu, s.gpu_temp_c) {
            (Some(g), Some(t)) => format!("{g:.0}% {t}°"),
            (Some(g), None) => format!("{g:.0}%"),
            (None, _) => "—".into(),
        };
        let mem_pct = if s.mem_total > 0 { s.mem_used * 100 / s.mem_total } else { 0 };
        [
            Tile { label: tr("CPU"), value: format!("{:.0}%", s.cpu), points: h.cpu.points(100.0), color: accent },
            Tile { label: tr("RAM"), value: format!("{mem_pct}%"), points: h.mem.points(100.0), color: C_MEM },
            Tile { label: tr("GPU"), value: gpu, points: h.gpu.points(100.0), color: C_GPU },
            Tile { label: tr("DISK"), value: fmt_rate(s.disk_bps), points: h.disk.points(RATE_FLOOR), color: C_DISK },
            Tile { label: tr("NET"), value: fmt_rate(s.net_bps), points: h.net.points(RATE_FLOOR), color: C_NET },
        ]
    }

    fn draw_list_head(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let find = RectF { w: FIND_W, ..r };
        let shade = if self.find.active() { 0x2A } else { 0x14 };
        p.round_rect(find, r.h / 2.0, faint(theme.text, shade));
        p.icon(GLYPH_FIND, RectF { x: find.x + 4.0, w: 14.0, ..find }, 9.0, theme.subtext);
        self.find.draw(p, RectF { x: find.x + 20.0, w: find.w - 26.0, ..find }, tr("Find an app"), 11.0);
        hits.push(HitRegion { rect: find, action: Action::Task(TaskAction::Find), drag: false });
        let open = RectF { x: r.x + r.w - 24.0, y: r.y, w: 24.0, h: r.h };
        p.icon(GLYPH_OPEN, open, 12.0, theme.subtext);
        hits.push(HitRegion { rect: open, action: Action::Task(TaskAction::OpenTaskManager), drag: false });
        let sort = self.sort.unwrap_or_default();
        let mut x = open.x - 6.0;
        let pill_st = TextStyle { size: 10.5, weight: 600, ..TextStyle::default() };
        for (label, by, least) in [(tr("Memory"), SortBy::Memory, 56.0), (tr("CPU"), SortBy::Cpu, 40.0)] {
            let w = (p.text_width(label, &pill_st).ceil() + 16.0).max(least);
            x -= w;
            let pill = RectF { x, y: r.y, w, h: r.h };
            let on = sort == by;
            let bg = on.then(|| faint(theme.accent, 0x33));
            let fg = if on { theme.accent } else { theme.subtext };
            draw_pill(p, pill, label, 10.5, bg, fg, TaskAction::SortBy(by), hits);
            x -= 4.0;
        }
    }

    fn draw_row(&self, p: &mut Painter, r: RectF, row: &AppRow, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let ending = endtask::target(&self.end) == Some(row.key.as_str());
        if ending {
            p.round_rect(r, 7.0, faint(C_DANGER, 0x26));
        }
        let icon = RectF { x: r.x + 4.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
        match row.exe_path.as_ref().and_then(|path| self.icons.get(path)).and_then(Option::as_ref) {
            Some(bmp) => p.image(bmp, icon, 3.0),
            None => p.icon(GLYPH_APP, icon, 12.0, theme.subtext),
        }
        let right = r.x + r.w;
        let name = RectF { x: r.x + 28.0, y: r.y, w: r.w - 28.0 - 150.0, h: r.h };
        p.text(&row.display, name, &TextStyle { size: 12.5, color: theme.text, ..TextStyle::default() });
        if ending {
            return self.draw_end_controls(p, RectF { x: right - 146.0, w: 146.0, ..r }, hits);
        }
        let cpu_c = if row.cpu >= 50.0 { C_HOT } else { theme.text };
        let num = TextStyle { size: 12.0, color: cpu_c, align: Align::Right, ..TextStyle::default() };
        p.text(&format!("{:.1}%", row.cpu), RectF { x: right - 150.0, w: 46.0, ..r }, &num);
        p.text(&fmt_mem(row.mem), RectF { x: right - 102.0, w: 62.0, ..r }, &TextStyle { color: theme.subtext, ..num });
        let end = RectF { x: right - 34.0, y: r.y + 1.0, w: 30.0, h: r.h - 2.0 };
        if row.admin {
            let st = TextStyle { size: 9.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("admin"), end, &st);
        } else if !row.protected {
            p.round_rect(end, 7.0, faint(theme.text, 0x10));
            p.icon(GLYPH_CLOSE, end, 9.0, theme.subtext);
            hits.push(HitRegion { rect: end, action: Action::Task(TaskAction::End(row.key.clone())), drag: false });
        }
    }

    /// Confirm / Closing… / Force end, and Cancel, right-aligned in `r`.
    fn draw_end_controls(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        // Each pill fits its words, and is never narrower than in English.
        let pill_st = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
        let cancel_w = (p.text_width(tr("Cancel"), &pill_st).ceil() + 20.0).max(54.0);
        let cancel = RectF { x: r.x + r.w - cancel_w, y: r.y + 1.0, w: cancel_w, h: r.h - 2.0 };
        let main = |w: f32| RectF { x: cancel.x - 6.0 - w, w, ..cancel };
        let end_action = match &self.end {
            EndState::Confirm { .. } => {
                let label = tr("End");
                let w = (p.text_width(label, &pill_st).ceil() + 20.0).max(48.0);
                Some((label, w, TaskAction::ConfirmEnd))
            }
            EndState::OfferForce { .. } => {
                let label = tr("Force end");
                let w = (p.text_width(label, &pill_st).ceil() + 20.0).max(78.0);
                Some((label, w, TaskAction::ForceEnd))
            }
            _ => None,
        };
        draw_pill(p, cancel, tr("Cancel"), 11.0, Some(faint(theme.text, 0x1A)), theme.text, TaskAction::Cancel, hits);
        let white = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
        match end_action {
            Some((label, w, act)) => draw_pill(p, main(w), label, 11.0, Some(C_DANGER), white, act, hits),
            None => {
                let st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
                p.text(tr("Closing…"), main(78.0), &st);
            }
        }
    }
}
