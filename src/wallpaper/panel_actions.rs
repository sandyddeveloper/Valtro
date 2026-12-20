//! Keyword submission, quality switching, and daily wallpaper automation helpers for `WallPanel`.

use super::sources::Section;
use super::state::daily_due;
use super::{daily, keyword, screen_size};
use crate::calendar::dates::Day;
use crate::config::WallpaperQuality;
use crate::events::AppEvent;
use crate::panels::Ctx;
use crate::settings::edit::{save_keys, toml_string};

use super::panel::WallPanel;

impl WallPanel {
    pub(super) fn see_to_daily(&mut self, ctx: &Ctx) {
        let Some(section) = ctx.cfg.wallpapers.section() else { return };
        let kw = keyword::clean_keyword(&ctx.cfg.wallpapers.keyword);
        let q = ctx.cfg.wallpapers.quality;
        self.start_daily(ctx, section, kw, q);
    }

    pub(super) fn start_daily(&mut self, ctx: &Ctx, section: Section, kw: String, quality: WallpaperQuality) {
        let today = Day::today().number();
        let now = super::state::now_ms();
        if self.daily_running || !daily_due(self.daily_at.as_ref(), now, today, section, &kw, quality) {
            return;
        }
        self.daily_running = true;
        self.daily_at = Some((now, today, section, kw.clone(), quality));
        daily(ctx.tx.clone(), section, kw, quality, screen_size());
    }

    /// Persists wallpaper keys to `config.toml`, refreshes open Settings, and updates `self.daily`.
    fn save_wallpapers(&mut self, ctx: &Ctx, keys: &[(&str, &str)]) -> bool {
        match save_keys("wallpapers", keys) {
            Ok(c) => {
                crate::settings::window::reread();
                ctx.tx.send(AppEvent::ConfigChanged);
                self.daily = c.wallpapers.section();
                self.quality = c.wallpapers.quality;
                true
            }
            Err(e) => {
                self.trouble = Some(e);
                false
            }
        }
    }

    /// Saves the typed topic keyword, switches to `Topic`, and triggers daily refresh if active.
    pub(super) fn apply_keyword(&mut self, ctx: &Ctx) {
        let kw = keyword::clean_keyword(&self.field.text);
        self.field.text = kw.clone();
        self.field.release();
        self.keyword = kw.clone();
        self.section = Section::Keyword;
        self.section_picked = true;
        self.trouble = None;
        self.shelves.remove(&Section::Keyword);
        self.save_wallpapers(ctx, &[("from", "\"keyword\""), ("keyword", &toml_string(&kw))]);
        self.look(ctx);
        if self.daily == Some(Section::Keyword) && !kw.is_empty() {
            self.daily_at = None;
            let q = self.quality;
            self.start_daily(ctx, Section::Keyword, kw, q);
        }
    }

    /// Toggles between 8K max-resolution saves and screen-native sizing.
    pub(super) fn toggle_quality(&mut self, ctx: &Ctx) {
        let next = match self.quality {
            WallpaperQuality::Best8K => WallpaperQuality::Native,
            WallpaperQuality::Native => WallpaperQuality::Best8K,
        };
        if !self.save_wallpapers(ctx, &[("quality", &toml_string(next.name()))]) {
            return;
        }
        self.shelves.clear();
        self.trouble = None;
        self.look(ctx);
        if let Some(s) = self.daily {
            self.daily_at = None;
            self.start_daily(ctx, s, self.keyword.clone(), next);
        }
    }

    /// The switch: this section gives a new picture every day, or none does.
    pub(super) fn toggle_daily(&mut self, ctx: &Ctx) {
        let on = self.daily != Some(self.section);
        let from = format!("\"{}\"", self.section.name());
        let keys = [("from", from.as_str()), ("daily", if on { "true" } else { "false" })];
        if self.save_wallpapers(ctx, &keys)
            && let Some(s) = self.daily
        {
            self.daily_at = None;
            self.start_daily(ctx, s, self.keyword.clone(), self.quality);
        }
    }
}
