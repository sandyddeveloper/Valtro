//! Auto-resizing calculation for closed and popup Dynamic Island pill widths.
//! Keeps the configured resting width as the floor and expands smoothly up to
//! the open pill width so clock, dates, Focus rings, Privacy chips, Vitals badges,
//! notifications, and music titles fit cleanly without mid-label truncation.

use crate::config::{IslandCfg, Theme};
use crate::controls::meeting::MeetingSnapshot;
use crate::controls::privacy::PrivacySnapshot;
use crate::layout::{OPEN_WIDTH_MIN, SizeClass, island_size_dip, shoulder_dip};
use crate::panels::{CountdownView, Live, StripIndicator, VitalsHud};
use crate::popups::{self as popup, PopupKind};
use crate::ui::painter::TextStyle;

use super::App;
use super::constants::{LIVE_ART, LIVE_BARS_W, LIVE_PAD};
use super::live_draw::{LiveMiddle, idle_content_w, live_middle, live_title_need, strip_indicator_w};
use super::pill_suite::{SuitePillInput, suite_reserve};
use super::pill_vitals::vitals_badge_reserve;

pub(super) struct FitInput<'a> {
    pub cfg: &'a IslandCfg,
    pub theme: &'a Theme,
    pub size: SizeClass,
    pub monitor_w_dip: f32,
    pub live: Option<&'a Live>,
    pub cv: Option<&'a CountdownView>,
    pub privacy: Option<&'a PrivacySnapshot>,
    pub meeting: Option<&'a MeetingSnapshot>,
    pub vitals: Option<&'a VitalsHud>,
    pub suite: &'a SuitePillInput,
    pub indicators: &'a [StripIndicator],
    pub alarm_active: bool,
    pub popup: Option<&'a PopupKind>,
    pub clock_on: bool,
}

fn dots_width(snap: &PrivacySnapshot) -> f32 {
    (if snap.cam_active() { 10.0 } else { 0.0 }) + (if snap.mic_active() { 10.0 } else { 0.0 })
}

pub(super) fn closed_size_dip(measure: impl Fn(&str, &TextStyle) -> f32, inp: &FitInput<'_>) -> (f32, f32) {
    let (base_w, h) = island_size_dip(inp.cfg, inp.size);
    if matches!(inp.size, SizeClass::Slim | SizeClass::Expanded) {
        return (base_w, h);
    }
    let sh = shoulder_dip(inp.cfg, inp.size);
    let max_w = inp.cfg.expanded_w.max(OPEN_WIDTH_MIN).min((inp.monitor_w_dip - 24.0).max(base_w));
    let busy = inp.alarm_active || inp.cv.is_some() || inp.privacy.is_some_and(PrivacySnapshot::any_active);
    let alarm_done = inp.alarm_active || inp.cv.is_some_and(|c| c.done);
    let priv_on = inp.privacy.filter(|s| s.any_active());

    let need_inner = match inp.size {
        SizeClass::Idle => {
            let vitals_r = vitals_badge_reserve(&measure, inp.size, inp.vitals, busy);
            let suite_r = suite_reserve(&measure, inp.cfg, inp.size, inp.suite, busy);
            let alarm_r = if alarm_done { 42.0 } else { 0.0 };
            let focus_l = if inp.cv.is_some_and(|c| c.focus) { 18.0 } else { 0.0 };
            let priv_r = inp.meeting.map_or_else(
                || priv_on.map_or(0.0, |s| 32.0 + dots_width(s)),
                |ms| super::meeting_loop::meeting_reserve(&measure, ms) + 6.0,
            );
            let label = inp.cv.map(|c| c.label.as_str()).or_else(|| priv_on.and_then(|s| s.active_app()));
            let mid = idle_content_w(&measure, inp.theme, inp.indicators.first(), label, inp.cfg.clock_scale());
            focus_l + mid + priv_r + alarm_r + suite_r + vitals_r
        }
        SizeClass::Collapsed | SizeClass::Music if inp.live.is_some() => {
            let l = inp.live.unwrap();
            let left = LIVE_PAD + LIVE_ART + 9.0;
            let right = LIVE_PAD + 4.0 + LIVE_BARS_W + 9.0
                + if alarm_done { 38.0 } else { 0.0 }
                + inp.meeting.map_or(if priv_on.is_some() { 24.0 } else { 0.0 }, |ms| super::meeting_loop::meeting_reserve(&measure, ms))
                + if inp.cv.is_some_and(|c| c.focus) { 20.0 } else { 0.0 };
            let mid = match live_middle(inp.size, inp.clock_on) {
                LiveMiddle::Title => live_title_need(&measure, l, inp.theme) + 6.0,
                LiveMiddle::Clock => idle_content_w(&measure, inp.theme, inp.indicators.first(), inp.cv.map(|c| c.label.as_str()), 1.0),
                LiveMiddle::Empty => 0.0,
            };
            left + mid + right
        }
        SizeClass::Collapsed | SizeClass::Music => {
            let vitals_r = vitals_badge_reserve(&measure, inp.size, inp.vitals, busy);
            let suite_r = suite_reserve(&measure, inp.cfg, inp.size, inp.suite, busy);
            let alarm_r = if alarm_done { 38.0 } else { 0.0 };
            let priv_r = inp.meeting.map_or_else(
                || priv_on.map_or(0.0, |s| 26.0 + dots_width(s)),
                |ms| super::meeting_loop::meeting_reserve(&measure, ms),
            );
            let ind_w: f32 = inp.indicators.iter().map(|i| strip_indicator_w(&measure, i, 16.0).max(16.0)).sum();
            let focus_st = TextStyle { size: 11.5, weight: 600, mono: true, ..TextStyle::default() };
            let sum_st = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
            let left_w = if let Some(cv) = inp.cv {
                32.0 + measure(&cv.label, &focus_st).ceil() + 8.0
            } else if let Some(sum) = inp.privacy.and_then(PrivacySnapshot::summary) {
                12.0 + measure(&sum, &sum_st).ceil() + 12.0
            } else {
                0.0
            };
            if left_w > 0.0 || ind_w > 0.0 || priv_r > 0.0 || alarm_r > 0.0 || suite_r > 0.0 || vitals_r > 0.0 {
                left_w.max(12.0) + ind_w + priv_r + alarm_r + 12.0 + suite_r + vitals_r
            } else {
                0.0
            }
        }
        SizeClass::Level | SizeClass::Popup => inp.popup.map_or(0.0, |k| popup::fit_width(&measure, k)),
        SizeClass::Slim | SizeClass::Expanded => 0.0,
    };
    (((need_inner + 2.0 * sh).clamp(base_w, max_w)).ceil(), h)
}

impl App {
    pub(super) fn fitted_size_dip(&mut self, size: SizeClass) -> (f32, f32) {
        let popup = if size.is_popup() { self.popups.current(Self::now_ms()).cloned() } else { None };
        let cfg = &self.cfg.current;
        let live = self.panels.iter().find_map(|p| p.live());
        let cv = self.panels.iter().find_map(|p| p.countdown_view()).or_else(|| self.eyecare_countdown());
        let vitals = self.panels.iter().find_map(|p| p.vitals_hud());
        let suite = self.suite_pill_input();
        let indicators: Vec<_> = self.panels.iter().filter_map(|p| p.strip_indicator()).collect();
        let privacy = cfg.island.privacy_bar.then_some(&self.privacy);
        let meeting = self.active_meeting();
        let mon_w = self.area.width().max(self.monitor.rect.width()) as f32 / self.monitor.scale.max(1.0);
        let inp = FitInput {
            cfg: &cfg.island,
            theme: cfg.active_theme(),
            size,
            monitor_w_dip: mon_w,
            live: live.as_ref(),
            cv: cv.as_ref(),
            privacy,
            meeting,
            vitals: vitals.as_ref(),
            suite: &suite,
            indicators: &indicators,
            alarm_active: self.has_active_alarm(),
            popup: popup.as_ref(),
            clock_on: cfg.music.clock,
        };
        closed_size_dip(|s, st| self.text.text_width(&self.dev.dwrite, s, st), &inp)
    }

    pub(super) fn current_size_dip(&self) -> (f32, f32) {
        let base = island_size_dip(&self.cfg.current.island, self.size);
        if matches!(self.size, SizeClass::Slim | SizeClass::Expanded) || self.target_rect.width() <= 0 || self.monitor.scale <= 0.0 {
            return base;
        }
        (self.target_rect.width() as f32 / self.monitor.scale, base.1)
    }

    pub(super) fn sync_closed_fit(&mut self, size: SizeClass) -> (f32, f32) {
        if matches!(size, SizeClass::Expanded | SizeClass::Slim) {
            return island_size_dip(&self.cfg.current.island, size);
        }
        let (w, _) = self.fitted_size_dip(size);
        let want_px = (w * self.monitor.scale).round() as i32;
        if !self.shrinking && (want_px - self.target_rect.width()).abs() > 1 {
            let _ = self.place(size, true);
        }
        self.current_size_dip()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Theme;

    fn mono_measure(s: &str, st: &TextStyle) -> f32 {
        s.chars().count() as f32 * st.size * 0.62
    }

    #[test]
    fn idle_pill_grows_beyond_baseline_when_vitals_and_badge_present() {
        let cfg = IslandCfg::default();
        let theme = Theme::default();
        let base = island_size_dip(&cfg, SizeClass::Idle).0;
        let vitals = VitalsHud { fps: 55, temp_c: Some(59.0), cooling: true, target_c: 55, fan_rpm: None };
        let ind = [StripIndicator { glyph: '\u{EA8F}', color: theme.accent, badge: Some("1".into()) }];
        let empty_suite = SuitePillInput::default();
        let (fit_w, _) = closed_size_dip(mono_measure, &FitInput {
            cfg: &cfg,
            theme: &theme,
            size: SizeClass::Idle,
            monitor_w_dip: 1920.0,
            live: None,
            cv: None,
            privacy: None,
            meeting: None,
            vitals: Some(&vitals),
            suite: &empty_suite,
            indicators: &ind,
            alarm_active: false,
            popup: None,
            clock_on: false,
        });
        assert!(fit_w > base, "expected Idle pill to auto-expand past {base}dp, got {fit_w}dp");
        assert!(fit_w <= cfg.expanded_w.max(OPEN_WIDTH_MIN));
    }

    #[test]
    fn collapsed_and_music_and_popup_expand_to_fit_longer_labels() {
        let cfg = IslandCfg::default();
        let theme = Theme::default();
        let privacy = PrivacySnapshot { cam_apps: vec!["Microsoft Teams Meeting".into()], mic_apps: vec!["OBS".into()], mic_muted: false };
        let empty_suite = SuitePillInput::default();
        let (col_w, _) = closed_size_dip(mono_measure, &FitInput {
            cfg: &cfg, theme: &theme, size: SizeClass::Collapsed, monitor_w_dip: 1920.0,
            live: None, cv: None, privacy: Some(&privacy), meeting: None, vitals: None, suite: &empty_suite, indicators: &[],
            alarm_active: false, popup: None, clock_on: false,
        });
        assert!(col_w > island_size_dip(&cfg, SizeClass::Collapsed).0);

        let song = Live {
            art: None, color: theme.accent, playing: true,
            title: "Symphony No. 9 Extended Concert Movement".into(),
            artist: "Philharmonic Orchestra Live Recording".into(),
            lyric: None, next_lyric_ms: None,
        };
        let (mus_w, _) = closed_size_dip(mono_measure, &FitInput {
            cfg: &cfg, theme: &theme, size: SizeClass::Music, monitor_w_dip: 1920.0,
            live: Some(&song), cv: None, privacy: Some(&privacy), meeting: None, vitals: None, suite: &empty_suite, indicators: &[],
            alarm_active: false, popup: None, clock_on: false,
        });
        assert!(mus_w > island_size_dip(&cfg, SizeClass::Music).0);
        assert!(mus_w <= cfg.expanded_w.max(OPEN_WIDTH_MIN));

        let long_popup = PopupKind::Notification { app: "Very Long Notification Application Title".into(), title: "Someone sent a detailed message that exceeds 380 dip".into(), aumid: String::new() };
        let (pop_w, _) = closed_size_dip(mono_measure, &FitInput {
            cfg: &cfg, theme: &theme, size: SizeClass::Popup, monitor_w_dip: 1920.0,
            live: None, cv: None, privacy: None, meeting: None, vitals: None, suite: &empty_suite, indicators: &[],
            alarm_active: false, popup: Some(&long_popup), clock_on: false,
        });
        assert!(pop_w > island_size_dip(&cfg, SizeClass::Popup).0);
        assert!(pop_w <= cfg.expanded_w.max(OPEN_WIDTH_MIN));
    }
}
