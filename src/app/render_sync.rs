//! Island surface redrawing, scrollbar/hover/bars compositor sync, and timer cadence.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::config::{Rgba, Theme};
use crate::layout::{RectF, SizeClass, island_size_dip, shoulder_dip};
use crate::log;
use crate::panels::PanelId;
use crate::popups as popup;
use crate::presence::Presence;
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::taskbar::clock;
use crate::ui::painter::draw_on;
use crate::ui::tabs::{draw_tabs, draw_update};
use crate::update::{self, Status};

use super::App;
use super::constants::{BAR_WAKE_MS, COUNTDOWN_MS, HOVER_ALPHA, LIVE_ART, LIVE_BARS_H, LIVE_BARS_W, LIVE_PAD, SNOW_MS, TIMER_IDLE, TIMER_LYRIC, TIMER_SNOW, TIMER_TICK};
pub(super) use super::live_draw::*;

impl App {
    /// Redraws the content surface for the current state.
    pub(super) fn redraw(&mut self) {
        self.redraw_core(true);
    }

    /// Lightweight animation frame redraw for continuous snowfall without resetting idle/lyric timers.
    pub(super) fn redraw_snow(&mut self) {
        let active = self.cfg.current.island.snow && self.size != SizeClass::Slim;
        crate::render::snow::WinterSnow::step_accumulation(&mut self.snow_acc, active, self.hover_x.is_some(), SNOW_MS as f32 / 1000.0);
        self.redraw_core(false);
    }

    fn redraw_core(&mut self, reset_timers: bool) {
        let theme = self.cfg.current.active_theme().clone();
        let (cw, ch) = island_size_dip(&self.cfg.current.island, self.size);
        let sh = shoulder_dip(&self.cfg.current.island, self.size);
        let full = RectF { x: sh, y: 0.0, w: cw - 2.0 * sh, h: ch };
        let size = self.size;
        let island_cfg = &self.cfg.current.island;
        let snow_on = island_cfg.snow && size != SizeClass::Slim;
        let snow_now = if snow_on { WinterSnow::now_ms() } else { 0 };
        let outer_cap = snow_on
            && island_cfg.shape == crate::config::Shape::Floating
            && island_cfg.top_offset >= 5.5
            && island_cfg.effect != crate::config::AmbientEffect::Embers;
        let snow_spec = SnowSpec {
            cap_h: if size == SizeClass::Expanded { 7.6 } else { 5.2 },
            corner_r: if size == SizeClass::Expanded { island_cfg.radius_expanded } else { island_cfg.radius_collapsed },
            frost_corners: true,
            density: if size == SizeClass::Expanded { 1.15 } else { 1.0 } * island_cfg.snow_density,
            effect: island_cfg.effect,
            wind: island_cfg.snow_wind,
            hover_x: self.hover_x,
            accumulation: self.snow_acc,
            outer_cap,
        };
        let active = self.active;
        let marker = self.ptr.tab_slide.frame(Self::now_ms());
        let order: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        let popup_kind = self.popups.current(Self::now_ms()).cloned();
        let live = self.panels.iter().find_map(|p| p.live());
        let glow = slim_glow(live.as_ref().map(|l| l.color), self.cfg.current.music.tint);
        self.follow_music_colour(live.as_ref().filter(|l| l.art.is_some()).map(|l| l.color));
        let clock_on = self.cfg.current.music.clock;
        let clock_scale = self.cfg.current.island.clock_scale();
        let panels = &mut self.panels;
        let mut hits = Vec::new();
        let mut shapes = Vec::new();
        let res = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, self.monitor.scale, |p| {
            if snow_on {
                WinterSnow::paint_back(p, full, snow_spec, snow_now);
            }
            match size {
                SizeClass::Expanded => {
                    p.keep_shapes();
                    let area = draw_tabs(p, full, &order, order[active], marker, &mut hits);
                    if matches!(update::status(), Status::Ready(_)) {
                        draw_update(p, full, order.len(), &mut hits);
                    }
                    panels[active].draw(p, area, &mut hits);
                    shapes = p.take_shapes();
                }
                SizeClass::Slim => {
                    if let Some(c) = glow {
                        p.round_rect(full, full.h / 2.0, c);
                    }
                }
                SizeClass::Idle => {
                    let dot = panels.iter().find_map(|p| p.strip_indicator());
                    draw_idle(p, full, &theme, dot, panels.iter().find_map(|p| p.countdown()), clock_scale);
                }
                SizeClass::Level | SizeClass::Popup if popup_kind.is_some() => {
                    if let Some(k) = &popup_kind {
                        popup::draw(p, full, k);
                    }
                }
                SizeClass::Collapsed | SizeClass::Music if live.is_some() => {
                    if let Some(l) = &live {
                        let r = RectF { x: full.x + LIVE_PAD, y: (full.h - LIVE_ART) / 2.0, w: LIVE_ART, h: LIVE_ART };
                        match &l.art {
                            Some(bmp) => p.image(bmp, r, 7.0),
                            None => p.icon('\u{E8D6}', r, 13.0, l.color),
                        }
                        match live_middle(size, clock_on) {
                            LiveMiddle::Title => draw_live_title(p, live_title_area(full), l, &theme),
                            LiveMiddle::Clock => {
                                let dot = panels.iter().find_map(|p| p.strip_indicator());
                                draw_idle(p, live_title_area(full), &theme, dot, panels.iter().find_map(|p| p.countdown()), 1.0);
                            }
                            LiveMiddle::Empty => {}
                        }
                    }
                }
                SizeClass::Level | SizeClass::Popup => {}
                SizeClass::Collapsed | SizeClass::Music => {
                    let indicators: Vec<_> = panels.iter().filter_map(|p| p.strip_indicator()).collect();
                    let widths: Vec<f32> = indicators.iter().map(|i| indicator_width(p, i, 16.0).max(16.0)).collect();
                    let mut x = full.x + full.w - 14.0 - widths.iter().sum::<f32>();
                    for (ind, w) in indicators.iter().zip(widths) {
                        draw_indicator(p, ind, RectF { x, y: 0.0, w, h: full.h }, 11.0, theme.accent);
                        x += w;
                    }
                }
            }
            if snow_on {
                WinterSnow::paint_cap(p, full, snow_spec, snow_now);
            }
        });
        if let Err(e) = res {
            log::debug(&format!("redraw failed: {e}"));
        }
        let frost_spec = if snow_on && self.visual.is_seen() { Some(snow_spec) } else { None };
        if let Err(e) = self.visual.paint_frost(
            &self.dev,
            self.monitor.scale,
            ((cw - 2.0 * sh) * self.monitor.scale).round(),
            &theme,
            &self.text,
            frost_spec,
            snow_now,
        ) {
            log::debug(&format!("frost cap failed: {e}"));
        }
        let seen = crate::ui::scroll::take();
        self.hits = hits;
        self.ptr.hover.set_shapes(shapes);
        self.apply_hover();
        self.sync_scrollbar(seen, false);
        if let Some(i) = seen {
            self.scroll_ctl.glide.limit(i.max());
            if !self.scroll_ctl.glide.moving() {
                self.scroll_ctl.glide.jump(i.offset);
            }
        }
        if reset_timers {
            self.update_tick();
        }
    }

    pub(super) fn sync_scrollbar(&mut self, now: Option<crate::ui::scroll::ScrollInfo>, hovered: bool) {
        let before = self.scroll_ctl.info;
        self.scroll_ctl.info = now;
        let thumb = now.and_then(|i| i.thumb());
        let moved = before.zip(now).is_some_and(|(a, b)| a.offset != b.offset || a.view != b.view);
        let near = now.zip(self.ptr.hover.pointer()).is_some_and(|(i, (x, y))| i.over(x, y));
        let wake = thumb.is_some() && (moved || hovered || near || self.scroll_ctl.bar_drag.is_some());
        if thumb == self.scroll_ctl.bar_shown && !wake {
            return;
        }
        if wake {
            self.scroll_ctl.bar_woke = Self::now_ms();
        }
        self.scroll_ctl.bar_shown = thumb;
        let s = self.monitor.scale;
        let px = thumb.map(|t| RectF { x: t.x * s, y: t.y * s, w: t.w * s, h: t.h * s });
        let text = self.cfg.current.active_theme().text;
        let col = Rgba(text.0, text.1, text.2, 0x8C);
        if let Err(e) = self.visual.set_scrollbar(px, crate::ui::scroll::THICK / 2.0 * s, col, wake, crate::ui::hover::animations_on()) {
            log::debug(&format!("scrollbar failed: {e}"));
        }
    }

    pub(super) fn apply_hover(&mut self) {
        if self.size != SizeClass::Expanded {
            self.ptr.hover.set_pointer(None);
        }
        let (cw, ch) = island_size_dip(&self.cfg.current.island, self.size);
        self.ptr.hover.set_area(RectF { x: 0.0, y: 0.0, w: cw, h: ch });
        if !self.ptr.hover.sync(&self.hits) {
            return;
        }
        let s = self.monitor.scale;
        let text = self.cfg.current.active_theme().text;
        let lit = self.ptr.hover.lit().map(|(r, radius)| (RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s }, radius * s));
        let (r, radius) = lit.unzip();
        if let Err(e) = self.visual.set_hover(r, radius.unwrap_or(0.0), Rgba(text.0, text.1, text.2, HOVER_ALPHA), crate::ui::hover::animations_on()) {
            log::debug(&format!("hover failed: {e}"));
        }
    }

    pub(super) fn update_tick(&mut self) {
        let want_snow = self.cfg.current.island.snow && !self.paused && self.presence != Presence::Hidden && self.size != SizeClass::Slim && self.visual.is_seen();
        if want_snow != self.snow_timer_on {
            self.snow_timer_on = want_snow;
            unsafe {
                if want_snow {
                    SetTimer(Some(self.hwnd()), TIMER_SNOW, SNOW_MS, None);
                } else {
                    self.snow_acc = 0.65;
                    let _ = KillTimer(Some(self.hwnd()), TIMER_SNOW);
                }
            }
        }
        let want = if self.size == SizeClass::Expanded {
            let panel = self.panels[self.active].tick_ms();
            if self.ptr.tab_slide.running() { Some(panel.unwrap_or(16).min(16)) } else { panel }
        } else {
            None
        };
        unsafe {
            if let Some(ms) = want {
                SetTimer(Some(self.hwnd()), TIMER_TICK, ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_TICK);
            }
            if self.shows_clock() {
                let counting = self.panels.iter().any(|p| p.countdown().is_some());
                SetTimer(Some(self.hwnd()), TIMER_IDLE, if counting { COUNTDOWN_MS } else { clock::delay_now() }, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_IDLE);
            }
            let live = (self.size == SizeClass::Music && !self.paused && self.presence != Presence::Hidden)
                .then(|| self.panels.iter().find_map(|p| p.live()))
                .flatten();
            if let Some(ms) = closed_lyric_delay(self.size, self.paused, self.presence, live.as_ref()) {
                SetTimer(Some(self.hwnd()), TIMER_LYRIC, ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd()), TIMER_LYRIC);
            }
        }
    }

    fn shows_clock(&self) -> bool {
        let live = self.panels.iter().any(|p| p.live().is_some());
        self.size == SizeClass::Idle
            || (matches!(self.size, SizeClass::Collapsed | SizeClass::Music) && live && live_middle(self.size, self.cfg.current.music.clock) == LiveMiddle::Clock)
    }

    pub(super) fn update_bars(&mut self) {
        let live = self.panels.iter().find_map(|p| p.live());
        let show = matches!(self.size, SizeClass::Collapsed | SizeClass::Music) && super::presence_loop::allows_island_action(self.paused, self.presence);
        let place = match (show, live) {
            (true, Some(l)) => {
                let (w, h) = island_size_dip(&self.cfg.current.island, self.size);
                let sh = shoulder_dip(&self.cfg.current.island, self.size);
                let s = self.monitor.scale;
                Some(((w - sh - LIVE_PAD - 4.0 - LIVE_BARS_W) * s, (h - LIVE_BARS_H) / 2.0 * s, LIVE_BARS_H * s, s, l.color))
            }
            _ => None,
        };
        if let Err(e) = self.visual.set_bars(place) {
            log::debug(&format!("bars failed: {e}"));
        }
    }

    pub(super) fn set_island_theme(&mut self) {
        if let Err(e) = self.visual.set_theme(&self.island_theme()) {
            log::debug(&format!("theme failed: {e}"));
        }
    }

    fn island_theme(&self) -> Theme {
        let theme = self.cfg.current.active_theme().clone();
        let theme = match self.tinted {
            Some(c) => Theme { tint: crate::render::music_tint(theme.tint, c), ..theme },
            None => theme,
        };
        if self.solid_now { solid_of(theme) } else { theme }
    }

    fn follow_music_colour(&mut self, live: Option<Rgba>) {
        let want = music_colour(live, self.cfg.current.music.tint, self.size);
        let solid = solid_closed(self.cfg.current.island.solid, self.size);
        if want != self.tinted || solid != self.solid_now {
            self.tinted = want;
            self.solid_now = solid;
            self.set_island_theme();
        }
    }

    pub(super) fn wake_scrollbar_if_due(&mut self, x: f32, y: f32) {
        if self.scroll_ctl.info.is_some_and(|i| i.over(x, y)) && Self::now_ms().saturating_sub(self.scroll_ctl.bar_woke) > BAR_WAKE_MS {
            self.sync_scrollbar(self.scroll_ctl.info, true);
        }
    }
}
