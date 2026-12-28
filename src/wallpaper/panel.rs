//! The Wallpapers tab: the sections' chips, and two rows of pictures that
//! scroll sideways.

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};

use super::render::wheel_step;
use super::sources::Section;
use super::state::{Changes, Shelf, now_ms, stale};
use super::{News, Pick, choose, look, screen_size};
use crate::calendar::dates::Day;
use crate::config::WallpaperQuality;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::upload_pbgra;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

/// User actions emitted by interactive controls in the Wallpapers tab.
#[derive(Clone, Debug, PartialEq)]
pub enum WallAction {
    Section(Section),
    Choose(Pick),
    SetLock(Pick),
    ToggleDaily,
    ToggleQuality,
    FocusKeyword,
    ApplyKeyword,
    ClearKeyword,
    Retry,
}

/// Wallpapers tab controller managing section feeds, keyword 8K search, and daily rotation.
#[derive(Default)]
pub struct WallPanel {
    pub(super) shelves: HashMap<Section, Shelf>,
    /// The section on view.
    pub(super) section: Section,
    /// Chosen by a click, so opening the tab keeps to it.
    pub(super) section_picked: bool,
    pub(super) thumbs: HashMap<Pick, ID2D1Bitmap1>,
    pub(super) current: Option<Pick>,
    pub(super) changes: Changes,
    pub(super) trouble: Option<String>,
    /// Current saved topic keyword for `Section::Keyword`.
    pub(super) keyword: String,
    /// Target save quality (`Best8K` or `Native`).
    pub(super) quality: WallpaperQuality,
    /// Inline topic search input field.
    pub(super) field: Field,
    /// Last daily check: `(timestamp, day, section, keyword, quality)`.
    pub(super) daily_at: Option<(u64, i64, Section, String, WallpaperQuality)>,
    pub(super) daily_running: bool,
    /// The section a new picture comes from every day, if that is on.
    pub(super) daily: Option<Section>,
    size: (u32, u32),
    open: bool,
}

impl WallPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn shelf(&mut self) -> &mut Shelf {
        self.shelves.entry(self.section).or_default()
    }

    pub(super) fn look(&mut self, ctx: &Ctx) {
        let today = Day::today().number();
        let (kw, q) = (self.keyword.clone(), self.quality);
        let shelf = self.shelf();
        let refresh = !shelf.looking && stale(shelf.looked, now_ms(), today);
        shelf.looking |= refresh;
        look(ctx.tx.clone(), self.section, kw, q, refresh);
    }

    fn news(&mut self, n: &News, ctx: &Ctx) {
        match n {
            News::Pictures(s, p) => self.shelves.entry(*s).or_default().pictures = p.clone(),
            News::Current(c) => self.current = Some(c.clone()),
            News::Thumb(..) if !self.open => {}
            News::Thumb(pick, b) => match upload_pbgra(ctx.dev, b.w, b.h, &b.px) {
                Ok(bmp) => {
                    self.thumbs.insert(pick.clone(), bmp);
                }
                Err(e) => log::debug(&format!("wallpaper card failed: {e}")),
            },
            News::Looked(s, r) => {
                let shelf = self.shelves.entry(*s).or_default();
                shelf.looking = false;
                shelf.looked = Some((now_ms(), Day::today().number(), r.is_ok()));
                if *s == self.section {
                    self.trouble = r.clone().err();
                }
            }
            News::Changed(r) => {
                self.trouble = r.clone().err();
                if let Some(next) = self.changes.done() {
                    choose(ctx.tx.clone(), next, self.size, self.quality.max_save());
                }
            }
            News::Daily(r) => {
                self.daily_running = false;
                if let Err(e) = r {
                    // Looked for again with the next tick.
                    self.daily_at = None;
                    self.trouble = Some(e.clone());
                }
            }
        }
    }
}

impl Panel for WallPanel {
    fn id(&self) -> PanelId {
        PanelId::Wallpapers
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.open = true;
        self.daily = ctx.cfg.wallpapers.section();
        let cfg_kw = super::keyword::clean_keyword(&ctx.cfg.wallpapers.keyword);
        let cfg_q = ctx.cfg.wallpapers.quality;
        if !self.field.active() && cfg_kw != self.keyword {
            self.keyword = cfg_kw.clone();
            self.field.text = cfg_kw;
            self.shelves.remove(&Section::Keyword);
        }
        if cfg_q != self.quality {
            self.quality = cfg_q;
            self.shelves.clear();
        }
        if !self.section_picked {
            self.section = ctx.cfg.wallpapers.from;
        }
        self.size = screen_size();
        self.trouble = None;
        self.shelf().scroll = 0.0;
        self.look(ctx);
        self.see_to_daily(ctx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        // The pictures are read again when next opened.
        self.open = false;
        self.field.release();
        self.thumbs = HashMap::new();
    }

    fn holds_open(&self) -> bool {
        self.field.active()
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match c {
            '\r' | '\n' => self.apply_keyword(ctx),
            '\u{1b}' => self.field.release(),
            _ => self.field.type_char(c),
        }
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, ctx: &mut Ctx) -> bool {
        if !self.field.active() {
            return false;
        }
        match key {
            VK_RETURN => self.apply_keyword(ctx),
            VK_ESCAPE => self.field.release(),
            _ => return false,
        }
        true
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.draw_panel(p, area, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Wall(a) = a else { return false };
        match a {
            WallAction::Section(s) => {
                self.field.let_go();
                if *s == self.section {
                    return false;
                }
                self.section = *s;
                self.section_picked = true;
                self.trouble = None;
                self.shelf().scroll = 0.0;
                self.look(ctx);
            }
            WallAction::Choose(pick) => {
                self.field.let_go();
                if self.changes.running.is_none() && self.current.as_ref() == Some(pick) {
                    return false;
                }
                self.trouble = None;
                if let Some(now) = self.changes.click(pick) {
                    choose(ctx.tx.clone(), now, self.size, self.quality.max_save());
                }
            }
            WallAction::SetLock(pick) => {
                self.field.let_go();
                super::lockscreen::apply_pick_async(pick.clone(), self.size, self.quality);
                self.trouble = Some(k!("Lock screen wallpaper updated").into());
            }
            WallAction::ToggleDaily => {
                self.field.let_go();
                self.toggle_daily(ctx);
            }
            WallAction::ToggleQuality => self.toggle_quality(ctx),
            WallAction::FocusKeyword => self.field.focus(ctx.hwnd),
            WallAction::ApplyKeyword => self.apply_keyword(ctx),
            WallAction::ClearKeyword => {
                self.field.text.clear();
                self.field.focus(ctx.hwnd);
            }
            WallAction::Retry => {
                self.shelf().looked = None;
                self.trouble = None;
                self.look(ctx);
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Wallpaper(n) => {
                self.news(n, ctx);
                true
            }
            AppEvent::DailyWallpaper => {
                self.see_to_daily(ctx);
                false
            }
            _ => false,
        }
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.shelf().scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.shelf().scroll -= delta as f32 / 120.0 * wheel_step();
        true
    }
}
