//! The clipboard panel: scrolling strip of cards with search, pin, delete, copy back and drag out.

mod render;
mod storage;
#[cfg(test)]
mod tests;

pub use render::{clear_confirmed, now_unix_ms, relative_time, tick_ms};

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use render::clamp_scroll;

use super::store::{ClipItem, ClipKind, ClipStore};
use super::watch;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

const HEAD_H: f32 = 26.0;
const CARD_W: f32 = 132.0;
const CARD_GAP: f32 = 10.0;
const SEARCH_W: f32 = 150.0;
pub(super) const THUMB_PX: u32 = 256;
pub(super) const MAX_THUMBS: usize = 24;
pub(super) const SAVE_EVERY_MS: u64 = 1000;
const WHEEL_STEP: f32 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub enum ClipAction {
    Tab(Option<ClipKind>),
    FocusSearch,
    Copy(u64),
    Pin(u64, bool),
    Delete(u64),
    ClearUnpinned,
    TogglePause,
    SkipApp(u64),
    DragStart(u64),
    GrabOcr,
    ToggleReveal(u64),
}

pub struct ClipPanel {
    pub(super) store: ClipStore,
    pub(super) next_id: u64,
    pub(super) tab: Option<ClipKind>,
    pub(super) search: Field,
    pub(super) paused: bool,
    pub(super) scroll: f32,
    pub(super) thumbs: HashMap<u64, ID2D1Bitmap1>,
    pub(super) dirty: bool,
    pub(super) last_save: u64,
    max_items: usize,
    pub(super) clear_armed: Option<u64>,
    pub(super) revealed: Option<u64>,
}

impl ClipPanel {
    pub fn new() -> Self {
        let max = crate::config::ClipboardCfg::default().max_items;
        let store = ClipStore::load(&storage::dir().join("history.json"), max);
        let next_id = store.items.iter().map(|i| i.id).max().unwrap_or(0) + 1;
        ClipPanel {
            store,
            next_id,
            tab: None,
            search: Field::default(),
            paused: false,
            scroll: 0.0,
            thumbs: HashMap::new(),
            dirty: false,
            last_save: 0,
            max_items: max,
            clear_armed: None,
            revealed: None,
        }
    }
}

impl Panel for ClipPanel {
    fn id(&self) -> PanelId {
        PanelId::Clipboard
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let ids: Vec<u64> = self.store.items.iter().take(MAX_THUMBS).map(|i| i.id).collect();
        for id in ids {
            self.load_thumb(id, ctx.dev);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.search.release();
        self.clear_armed = None;
        self.save(true);
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let head = RectF { h: HEAD_H, ..area };
        self.draw_head(p, head, hits);
        let strip = RectF { y: area.y + HEAD_H + 10.0, h: area.h - HEAD_H - 12.0, ..area };
        let shown: Vec<ClipItem> = self.store.search(&self.search.text, self.tab).into_iter().cloned().collect();
        if shown.is_empty() {
            self.draw_empty(p, strip);
            return;
        }
        self.scroll = clamp_scroll(self.scroll, shown.len(), CARD_W, CARD_GAP, strip.w);
        crate::ui::scroll::report(strip, self.scroll, shown.len() as f32 * (CARD_W + CARD_GAP) - CARD_GAP, true, WHEEL_STEP);
        let now = now_unix_ms();
        p.push_clip(strip);
        for (i, it) in shown.iter().enumerate() {
            let x = strip.x + i as f32 * (CARD_W + CARD_GAP) - self.scroll;
            if x + CARD_W < strip.x || x > strip.x + strip.w {
                continue;
            }
            self.draw_card(p, RectF { x, w: CARD_W, ..strip }, it, now, hits);
        }
        p.pop_clip();
        hits.retain(|h| !matches!(h.action, Action::Clip(_)) || h.rect.y < strip.y || overlaps(h.rect, strip));
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Clip(a) = a else { return false };
        match a {
            ClipAction::Tab(k) => {
                self.tab = *k;
                self.scroll = 0.0;
            }
            ClipAction::FocusSearch => self.search.focus(ctx.hwnd),
            ClipAction::Copy(id) => {
                self.search.release();
                if self.copy_back(*id, ctx.hwnd) {
                    let (fg, class) = watch::foreground();
                    if watch::should_paste(ctx.cfg.clipboard.paste_on_click, class.as_deref(), fg == ctx.hwnd) {
                        watch::send_paste();
                    }
                }
            }
            ClipAction::SkipApp(id) => {
                let Some(app) = self.store.items.iter().find(|i| i.id == *id).and_then(|i| i.app.clone()) else { return true };
                let mut skip = ctx.cfg.clipboard.skip_apps.clone();
                if !skip.contains(&app) {
                    skip.push(app.clone());
                }
                if let Err(e) = crate::settings::edit::save_key("clipboard", "skip_apps", &crate::settings::edit::toml_array(&skip)) {
                    log::debug(&format!("clipboard: {e}"));
                }
                let gone: Vec<u64> = self.store.items.iter().filter(|i| !i.pinned && i.app.as_deref() == Some(&app)).map(|i| i.id).collect();
                for id in gone {
                    let f = self.store.remove(id);
                    self.delete_files(f.into_iter().collect());
                    self.thumbs.remove(&id);
                }
                self.dirty = true;
                self.save(false);
            }
            ClipAction::Pin(id, on) => {
                self.store.pin(*id, *on);
                self.dirty = true;
                self.save(false);
            }
            ClipAction::Delete(id) => {
                let f = self.store.remove(*id);
                self.delete_files(f.into_iter().collect());
                self.thumbs.remove(id);
                self.dirty = true;
                self.save(false);
            }
            ClipAction::ClearUnpinned => {
                if !clear_confirmed(self.clear_armed, tick_ms()) {
                    self.clear_armed = Some(tick_ms());
                    return true;
                }
                self.clear_armed = None;
                let files = self.store.clear_unpinned();
                self.delete_files(files);
                self.thumbs.retain(|_, _| false);
                self.dirty = true;
                self.save(true);
            }
            ClipAction::TogglePause => self.paused = !self.paused,
            ClipAction::DragStart(id) => self.drag_out(*id),
            ClipAction::GrabOcr => super::ocr::grab_screen_text(ctx.hwnd),
            ClipAction::ToggleReveal(id) => {
                self.revealed = if self.revealed == Some(*id) { None } else { Some(*id) };
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        if !matches!(e, AppEvent::ClipboardChanged) || !ctx.cfg.clipboard.enabled {
            return false;
        }
        if self.max_items != ctx.cfg.clipboard.max_items {
            self.max_items = ctx.cfg.clipboard.max_items;
            self.store.set_max(self.max_items);
        }
        match watch::read(ctx.hwnd, self.paused, ctx.cfg.clipboard.capture_private, &ctx.cfg.clipboard.skip_apps) {
            Some((c, private, app)) => {
                self.capture(c, private, app, ctx.dev);
                true
            }
            None => {
                self.save(false);
                false
            }
        }
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.search.active() {
            return false;
        }
        if c == '\u{1b}' && self.search.text.is_empty() {
            self.search.release();
            return true;
        }
        self.search.type_char(c);
        self.scroll = 0.0;
        true
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }
}

impl Drop for ClipPanel {
    fn drop(&mut self) {
        self.save(true);
    }
}

fn overlaps(a: RectF, b: RectF) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x
}
