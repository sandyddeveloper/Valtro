//! Row, recent-grid, icon, and hint rendering + navigation geometry for `SearchPanel`.

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP};

use super::{SearchAction, SearchPanel};
use super::super::{Found, Target};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub const FIELD_H: f32 = 34.0;
pub const FIELD_GAP: f32 = 8.0;
pub const ROW_H: f32 = 30.0;
pub const RECENT_HEAD: f32 = 22.0;
const RECENT_ROW: f32 = 26.0;
pub const COLUMNS: usize = 2;
const COLUMN_GAP: f32 = 12.0;
const FORGET_W: f32 = 24.0;
const ICON: f32 = 18.0;
const DETAIL_W: f32 = 190.0;
const SHOW_W: f32 = 26.0;

const GLYPH_APP: char = '\u{ECAA}';
const GLYPH_SETTINGS: char = '\u{E713}';
const GLYPH_FILE: char = '\u{E8A5}';
const GLYPH_WEB: char = '\u{E774}';
const GLYPH_FORGET: char = '\u{E711}';
const GLYPH_FOLDER: char = '\u{E838}';
const GLYPH_SUM: char = '\u{E8EF}';

pub fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn recent_fit(room: f32) -> (usize, f32) {
    let rows = ((room / RECENT_ROW).floor() as usize).max(1);
    (rows, room.max(RECENT_ROW) / rows as f32)
}

pub fn scroll_to_show(scroll: f32, selected: usize, room: f32) -> f32 {
    let (top, bottom) = (selected as f32 * ROW_H, (selected + 1) as f32 * ROW_H);
    if top < scroll {
        top
    } else if bottom > scroll + room {
        bottom - room
    } else {
        scroll
    }
}

pub fn whole_rows(scroll: f32, room: f32) -> (usize, usize) {
    let first = (scroll / ROW_H - 0.001).ceil().max(0.0) as usize;
    let end = ((scroll + room) / ROW_H + 0.001).floor() as usize;
    (first, end.saturating_sub(1).max(first))
}

pub fn moved(selected: usize, key: VIRTUAL_KEY, rows: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    Some(match key {
        VK_DOWN => (selected + 1).min(last),
        VK_UP => selected.saturating_sub(1),
        VK_NEXT => (selected + rows.max(1)).min(last),
        VK_PRIOR => selected.saturating_sub(rows.max(1)),
        _ => return None,
    })
}

pub fn moved_across(selected: usize, key: VIRTUAL_KEY, rows: usize, count: usize) -> Option<usize> {
    match key {
        VK_RIGHT => Some(if selected + rows < count { selected + rows } else { selected }),
        VK_LEFT => Some(if selected >= rows { selected - rows } else { selected }),
        _ => moved(selected, key, rows, count),
    }
}

pub fn icon_of(t: &Target) -> Option<String> {
    match t {
        Target::App(id) => Some(format!("shell:AppsFolder\\{id}")),
        Target::File(path) => Some(path.clone()),
        Target::Page(_) | Target::Web(_) | Target::Answer(_) | Target::Color(_, _) | Target::PhoneFile { .. } | Target::TodoItem(_) | Target::NoteItem(_) | Target::Tab(_) | Target::Command(_) => None,
    }
}

fn glyph_of(t: &Target) -> char {
    match t {
        Target::App(_) => GLYPH_APP,
        Target::Page(_) => GLYPH_SETTINGS,
        Target::File(_) => GLYPH_FILE,
        Target::Web(_) => GLYPH_WEB,
        Target::Answer(_) | Target::Color(_, _) => GLYPH_SUM,
        Target::PhoneFile { .. } => '\u{E8EA}',
        Target::TodoItem(_) => '\u{E73A}',
        Target::NoteItem(_) => '\u{E8B7}',
        Target::Tab(id) => id.glyph(),
        Target::Command(cmd) => super::super::palette::glyph_of(*cmd),
    }
}

impl SearchPanel {
    pub(super) fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let f = &self.found[i];
        let here = i == self.selected && !self.waits_for_word();
        if here {
            p.round_rect(r, 9.0, faint(theme.text, 0x1C));
        }
        let x = self.draw_icon(p, r, f);
        hits.push(HitRegion { rect: r, action: Action::Search(SearchAction::Open(i)), drag: false });
        let mut right = r.x + r.w - 10.0;
        if here && matches!(f.target, Target::File(_)) {
            let b = RectF { x: right - SHOW_W + 4.0, y: r.y, w: SHOW_W, h: r.h };
            p.icon(GLYPH_FOLDER, b, 13.0, theme.text);
            hits.push(HitRegion { rect: b, action: Action::Search(SearchAction::Show(i)), drag: false });
            right = b.x - 4.0;
        }
        let name_st = TextStyle { size: 13.0, weight: if here { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
        let name_w = if f.detail.is_empty() {
            right - x
        } else {
            (right - x - DETAIL_W).max(120.0).max((p.text_width(f.shown_name(), &name_st) + 2.0).min(right - x - 60.0))
        };
        p.text(f.shown_name(), RectF { x, y: r.y, w: name_w, h: r.h }, &name_st);
        let dx = x + name_w + 10.0;
        let detail = if here && self.failed { tr("Couldn't be opened") } else { f.shown_detail() };
        if !detail.is_empty() && right > dx {
            let st = TextStyle { size: 11.5, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
            p.text(detail, RectF { x: dx, y: r.y, w: right - dx, h: r.h }, &st);
        }
    }

    pub(super) fn draw_recent(&self, p: &mut Painter, list: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let head = RectF { x: list.x + 9.0, w: list.w - 18.0, h: RECENT_HEAD, ..list };
        let st = TextStyle { size: 11.5, weight: 600, color: theme.subtext, ..TextStyle::default() };
        p.text(tr("Recent"), head, &st);
        p.text(tr("Clear"), head, &TextStyle { align: Align::Right, ..st });
        let clear_w = p.text_width(tr("Clear"), &st).ceil() + 18.0;
        let clear = RectF { x: head.x + head.w - clear_w + 9.0, w: clear_w, ..head };
        hits.push(HitRegion { rect: clear, action: Action::Search(SearchAction::ForgetAll), drag: false });
        let w = (list.w - COLUMN_GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
        let (_, row_h) = recent_fit(list.h - RECENT_HEAD);
        for i in 0..self.found.len().min(self.rows * COLUMNS) {
            let (column, row) = (i / self.rows, i % self.rows);
            let r = RectF { x: list.x + column as f32 * (w + COLUMN_GAP), y: list.y + RECENT_HEAD + row as f32 * row_h, w, h: row_h };
            self.draw_recent_row(p, r, i, hits);
        }
    }

    fn draw_recent_row(&self, p: &mut Painter, r: RectF, i: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let f = &self.found[i];
        let here = i == self.selected && !self.waits_for_word();
        if here {
            p.round_rect(r, 9.0, faint(theme.text, 0x1C));
        }
        let x = self.draw_icon(p, r, f);
        let forget = RectF { x: r.x + r.w - FORGET_W - 4.0, w: FORGET_W, ..r };
        p.icon(GLYPH_FORGET, forget, 9.0, theme.subtext);
        let st = TextStyle { size: 13.0, color: theme.text, ..TextStyle::default() };
        let name = if here && self.failed { tr("Couldn't be opened") } else { f.shown_name() };
        p.text(name, RectF { x, w: forget.x - x - 4.0, ..r }, &st);
        hits.push(HitRegion { rect: r, action: Action::Search(SearchAction::Open(i)), drag: false });
        hits.push(HitRegion { rect: forget, action: Action::Search(SearchAction::Forget(i)), drag: false });
    }

    fn draw_icon(&self, p: &mut Painter, r: RectF, f: &Found) -> f32 {
        let icon = RectF { x: r.x + 9.0, y: r.y + (r.h - ICON) / 2.0, w: ICON, h: ICON };
        let color = p.theme.subtext;
        if let Target::Color(rgba, _) = &f.target {
            p.round_rect(icon, 5.0, *rgba);
            p.round_rect_stroke(icon, 5.0, 1.0, faint(p.theme.text, 0x45));
            return icon.x + ICON + 10.0;
        }
        match icon_of(&f.target).and_then(|of| self.icons.get(&of)) {
            Some(bmp) => p.scaled_image(bmp, icon),
            None => p.icon(glyph_of(&f.target), icon, 14.0, color),
        }
        icon.x + ICON + 10.0
    }

    pub(super) fn draw_hint(&self, p: &mut Painter, r: RectF) {
        let theme = p.theme.clone();
        let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        let y = r.y + r.h / 2.0 - 22.0;
        p.text(tr("Apps, Windows settings and your files, by name"), RectF { y, h: 20.0, ..r }, &st);
        let keys = if self.no_files {
            tr("Windows' search isn't running, so files are left out")
        } else {
            tr("Enter opens  ·  Ctrl+Enter shows the folder  ·  Esc closes")
        };
        p.text(keys, RectF { y: y + 22.0, h: 20.0, ..r }, &TextStyle { size: 11.5, ..st });
    }
}
