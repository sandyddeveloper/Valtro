//! The Search tab: a field, and what it finds below.

mod actions;
mod launch;
mod render;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_UP};

use render::{FIELD_GAP, FIELD_H, RECENT_HEAD, ROW_H, faint, moved, moved_across, recent_fit, scroll_to_show, whole_rows};

use super::index::Files;
use super::recent::Recent;
use super::shell::Shell;
use super::{AppItem, Found, News};
use crate::config::data_dir;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::upload_pbgra;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

pub(super) const ICON_PX: i32 = 32;
pub(super) const MOST_ICONS: usize = 300;
const GLYPH_SEARCH: char = '\u{E721}';
const WHEEL_STEP: f32 = ROW_H * 2.0;

#[derive(Clone, Debug, PartialEq)]
pub enum SearchAction {
    Focus,
    Open(usize),
    Show(usize),
    Forget(usize),
    ForgetAll,
}

#[derive(Default)]
pub struct SearchPanel {
    pub(super) field: Field,
    pub(super) apps: Vec<AppItem>,
    pub(super) files: Vec<String>,
    pub(super) no_files: bool,
    pub(super) asked: u64,
    pub(super) found: Vec<Found>,
    pub(super) recent: Recent,
    pub(super) selected: usize,
    pub(super) web_meant: bool,
    pub(super) failed: bool,
    scroll: f32,
    room: f32,
    pub(super) seen: usize,
    rows: usize,
    pub(super) icons: HashMap<String, ID2D1Bitmap1>,
    pub(super) icons_asked: HashSet<String>,
    pub(super) shell: Option<Shell>,
    pub(super) index: Option<Files>,
}

impl SearchPanel {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Panel for SearchPanel {
    fn id(&self) -> PanelId {
        PanelId::Search
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let shell = self.shell.get_or_insert_with(|| Shell::start(ctx.tx.clone()));
        shell.apps();
        super::super::convert::warm_fx();
        self.index.get_or_insert_with(|| Files::start(ctx.tx.clone()));
        if !self.recent.is_loaded() {
            self.recent = Recent::load(data_dir().join("search.json"));
        }
        self.refresh();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.field.text.clear();
        self.files.clear();
        self.found.clear();
        self.selected = 0;
        self.scroll = 0.0;
        self.seen = 0;
        self.asked += 1;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let bar = RectF { h: FIELD_H, ..area };
        p.round_rect(bar, FIELD_H / 2.0, faint(theme.text, if self.field.active() { 0x20 } else { 0x14 }));
        p.icon(GLYPH_SEARCH, RectF { x: bar.x + 8.0, w: 28.0, ..bar }, 14.0, theme.subtext);
        self.field.draw(p, RectF { x: bar.x + 40.0, w: bar.w - 56.0, ..bar }, tr("Search"), 14.0);
        hits.push(HitRegion { rect: bar, action: Action::Search(SearchAction::Focus), drag: false });
        let list = RectF { y: area.y + FIELD_H + FIELD_GAP, h: area.h - FIELD_H - FIELD_GAP, ..area };
        if self.shows_recent() && !self.found.is_empty() {
            self.rows = recent_fit(list.h - RECENT_HEAD).0;
            self.draw_recent(p, list, hits);
            return;
        }
        self.rows = ((list.h / ROW_H).floor() as usize).max(1);
        if self.found.is_empty() {
            self.draw_hint(p, list);
            return;
        }
        let content = self.found.len() as f32 * ROW_H;
        self.room = list.h;
        if self.seen != self.selected {
            self.scroll = scroll_to_show(self.scroll, self.selected, list.h);
            self.seen = self.selected;
        }
        self.scroll = self.scroll.clamp(0.0, (content - list.h).max(0.0));
        crate::ui::scroll::report(list, self.scroll, content, false, WHEEL_STEP);
        let first = (self.scroll / ROW_H) as usize;
        let into = self.scroll - first as f32 * ROW_H;
        p.push_clip(list);
        for (k, i) in (first..self.found.len()).take(self.rows + 2).enumerate() {
            let at = RectF { y: list.y + k as f32 * ROW_H - into, h: ROW_H, ..list };
            let before = hits.len();
            self.draw_row(p, at, i, hits);
            for h in &mut hits[before..] {
                let (top, bottom) = (h.rect.y.max(list.y), (h.rect.y + h.rect.h).min(list.y + list.h));
                h.rect = RectF { y: top, h: (bottom - top).max(0.0), ..h.rect };
            }
        }
        p.pop_clip();
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Search(a) = a else { return false };
        match a {
            SearchAction::Focus => self.field.focus(ctx.hwnd),
            SearchAction::Open(i) => self.run(*i, false, ctx),
            SearchAction::Show(i) => self.run(*i, true, ctx),
            SearchAction::Forget(i) => {
                if let Some(f) = self.found.get(*i) {
                    self.recent.forget(&f.target);
                    self.refresh();
                }
            }
            SearchAction::ForgetAll => {
                self.recent.clear();
                self.refresh();
            }
        }
        true
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        match c {
            '\r' => self.enter(false, ctx),
            '\n' => self.enter(true, ctx),
            '\u{1b}' if self.field.text.is_empty() => ctx.tx.send(AppEvent::CloseIsland),
            _ => {
                let (before, chosen) = (self.field.text.clone(), self.field.all_selected());
                self.field.type_char(c);
                if self.field.text == before {
                    return self.field.all_selected() != chosen;
                }
                self.look();
            }
        }
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        let to = if self.shows_recent() { moved_across(self.selected, key, self.rows, self.found.len()) } else { moved(self.selected, key, self.rows, self.found.len()) };
        let Some(to) = to else { return false };
        self.selected = to;
        (self.web_meant, self.failed) = (true, false);
        true
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        self.scroll = offset;
        if self.found.is_empty() {
            return;
        }
        let (first, last) = whole_rows(offset, self.room);
        let to = self.selected.clamp(first, last.min(self.found.len() - 1));
        if to != self.selected {
            self.selected = to;
            (self.web_meant, self.failed) = (true, false);
        }
        self.seen = self.selected;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let key = if delta > 0 { VK_UP } else { VK_DOWN };
        let to = moved(self.selected, key, self.rows, self.found.len());
        let changed = to.is_some_and(|t| t != self.selected);
        self.selected = to.unwrap_or(self.selected);
        if changed {
            (self.web_meant, self.failed) = (true, false);
        }
        changed
    }

    fn holds_open(&self) -> bool {
        self.field.has_keyboard()
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let AppEvent::Search(news) = e else { return false };
        match news {
            News::Apps(list) => {
                self.apps = list.clone();
                self.refresh();
            }
            News::Files { asked, paths } => {
                if *asked != self.asked {
                    return false;
                }
                self.no_files = paths.is_none();
                self.files = paths.clone().unwrap_or_default();
                self.refresh();
            }
            News::Icon { of, size, pixels } => match upload_pbgra(ctx.dev, size.0, size.1, pixels) {
                Ok(bmp) => {
                    self.icons.insert(of.clone(), bmp);
                }
                Err(e) => log::debug(&format!("search icon failed: {e}")),
            },
        }
        true
    }
}
