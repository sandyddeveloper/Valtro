//! Scene construction, redraws, clock timer, and status state refreshes.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::bar::{BarScene, Mic, Sound};
use super::hide::Place;
use super::{Host, LANG_WATCH_MS, SNOW_MS, TIMER_CLOCK, TIMER_LANG_WATCH, TIMER_SNOW, clock, lang, net};
use crate::notifications::store::NotifItem;

/// The speaker's level and mute; `None` without one.
pub(super) fn speaker() -> Option<Sound> {
    let (level, muted) = crate::controls::audio::Audio::new().ok()?.volume()?;
    Some(Sound::of(level, muted))
}

pub(super) fn mic_muted() -> Option<bool> {
    crate::controls::audio::Audio::new().ok()?.mic_muted()
}

/// The keyboard language to show: `None` when off or with only one.
pub(super) fn shown_lang(on: bool) -> Option<lang::LangLabel> {
    lang::worth_showing(on, lang::layouts()).then(lang::current).flatten()
}

impl Host {
    fn scene(&mut self, i: usize) -> BarScene {
        let hwnd = self.bars[i].hwnd;
        let tasks = self.task_cells(i);
        let (tray, chevron) = self.tray_scene(i);
        BarScene {
            clock: self.cfg.clock.then(|| if self.bars[i].side.is_vertical() { clock::clock_text_short() } else { clock::clock_text() }),
            accent: self.theme.accent,
            hover: self.hover.filter(|(h, _)| *h == hwnd.0 as isize).map(|(_, p)| p),
            search: self.cfg.search,
            apps: self.cfg.apps_button,
            workspaces: self.cfg.workspaces.then(|| { let ws = super::desktops::read(); (ws.current + 1, ws.count) }),
            mic: self.mic_button(),
            lang: self.lang.clone(),
            start_logo: self.cfg.start_logo,
            start: self.cfg.start,
            battery: self.battery,
            net: self.cfg.network.then_some(self.net),
            net_rates: self.live.as_ref().map(|l| l.rates),
            sound: self.sound.filter(|_| self.cfg.sound),
            quick: self.cfg.quick.shows(self.battery.is_some()),
            tasks,
            tray,
            chevron,
            desktop: self.cfg.desktop,
            desktop_line: self.cfg.desktop_line,
        }
        .with_tray(self.bar_has_tray(i))
    }

    /// Draws dock `i`; one that is tucked away is drawn when it comes out.
    pub(super) fn redraw(&mut self, i: usize) {
        if self.bars[i].hiding.place() != Place::Out {
            return;
        }
        let scene = self.scene(i);
        self.bars[i].draw(&self.dev, &self.text, &self.theme, scene);
        if self.main_bar() == Some(i) {
            self.publish_tray_rects_for(Some(i));
        }
    }

    pub(super) fn redraw_all(&mut self) {
        for i in 0..self.bars.len() {
            self.redraw(i);
        }
    }

    /// One-shot timer for the next minute; re-armed on every tick.
    pub(super) fn arm_clock(&self) {
        if let Some(b) = self.bars.first() {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_CLOCK, clock::delay_now(), None);
                SetTimer(Some(b.hwnd), TIMER_LANG_WATCH, LANG_WATCH_MS, None);
            }
        }
    }

    /// The microphone's button, when this PC has one and it is on.
    pub(super) fn mic_button(&self) -> Option<Mic> {
        let muted = self.mic.filter(|_| self.cfg.mic)?;
        Some(Mic { muted, in_use: self.tray_view.mic_use.is_some() })
    }

    pub(super) fn refresh_mic(&mut self) {
        let now = mic_muted();
        if now != self.mic {
            self.mic = now;
            self.refresh_tray();
            self.redraw_all();
        }
    }

    /// Redraws only when the speaker's glyph would change.
    pub(super) fn refresh_sound(&mut self, now: Option<(f32, bool)>) {
        self.update_sound_tip(now);
        let now = match now {
            Some((level, muted)) => Some(Sound::of(level, muted)),
            None => speaker(),
        };
        if now != self.sound {
            self.sound = now;
            self.redraw_all();
        }
    }

    /// Redraws only when the battery changed (its cell can come or go).
    pub(super) fn refresh_battery(&mut self) {
        let now = crate::controls::system::battery();
        if now != self.battery {
            self.battery = now;
            self.redraw_all();
        }
    }

    /// The keyboard language may have changed: draw it again if so.
    pub(super) fn refresh_lang(&mut self) {
        let now = shown_lang(self.cfg.language);
        if now != self.lang {
            self.lang = now;
            self.redraw_all();
        }
    }

    pub(super) fn any_bar_shown(&self) -> bool {
        !super::paused() && self.bars.iter().any(|b| b.hiding.place() == Place::Out)
    }

    /// Arms or disarms the 30fps taskbar snowfall repaint timer based on `cfg.snow` and dock visibility.
    pub(super) fn sync_snow_timer(&mut self) {
        let want = self.cfg.snow && self.any_bar_shown();
        if want == self.snow_timer_on {
            return;
        }
        self.snow_timer_on = want;
        if let Some(b) = self.bars.first() {
            unsafe {
                if want {
                    SetTimer(Some(b.hwnd), TIMER_SNOW, SNOW_MS, None);
                } else {
                    let _ = KillTimer(Some(b.hwnd), TIMER_SNOW);
                }
            }
        }
    }

    pub(super) fn tick_snow(&mut self) {
        let dt_s = SNOW_MS as f32 / 1000.0;
        for b in &mut self.bars {
            if b.hiding.place() == Place::Out {
                b.snow.step(dt_s);
                b.repaint(&self.dev, &self.text, &self.theme);
            }
        }
    }

    pub(super) fn tick(&mut self) {
        self.keep_space();
        self.battery = crate::controls::system::battery();
        self.lang = shown_lang(self.cfg.language);
        self.net = net::link();
        self.redraw_all();
        self.arm_clock();
    }

    pub(super) fn on_notifications(&mut self, all: &[NotifItem]) {
        self.badges.update(all);
        self.saw_active();
        self.redraw_all();
    }
}
