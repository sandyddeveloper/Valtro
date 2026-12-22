//! Closed-pill Live Activity rendering and direct click dispatch:
//! Privacy camera/mic dots + Quick Mute button, plus Pomodoro Focus countdown ring.

use windows::Win32::Foundation::LPARAM;

use crate::config::{Rgba, Theme};
use crate::controls::audio::Audio;
use crate::controls::meeting::MeetingSnapshot;
use crate::controls::privacy::PrivacySnapshot;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::{RectF, SizeClass};
use crate::panels::{CountdownView, Ctx, PanelId, StripIndicator};
use crate::taskbar;
use crate::ui::hit::{Action, HitRegion, hit_test};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::WidgetAction;
use crate::widgets::timer_card::arc;

use super::App;
use super::constants::{LIVE_ART, LIVE_BARS_W, LIVE_PAD};
use super::live_draw::{draw_idle, draw_indicator, draw_live_title, indicator_width, live_middle, live_title_area, LiveMiddle};
use crate::panels::Live;

pub(super) const CAM_GREEN: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);
pub(super) const MIC_AMBER: Rgba = Rgba(0xFF, 0x9F, 0x0A, 0xFF);
pub(super) const MIC_MUTED: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const GLYPH_MIC: char = '\u{E720}';
const GLYPH_MIC_OFF: char = '\u{EC54}';
const GLYPH_PAUSE: char = '\u{E769}';
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);

fn draw_alarm_chip(p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) { p.round_rect(r, r.h / 2.0, MIC_MUTED); p.text(tr("Off"), r, &TextStyle { size: 10.0, weight: 700, color: WHITE, align: Align::Center, ..TextStyle::default() }); hits.push(HitRegion { rect: r, action: Action::StopAlarm, drag: false }); }
pub(super) fn faint(c: Rgba, a: u8) -> Rgba { Rgba(c.0, c.1, c.2, a) }

/// Draws a miniature circular progress ring centered inside `box_r`.
pub(super) fn draw_mini_ring(p: &mut Painter, box_r: RectF, cv: &CountdownView, accent: Rgba) {
    let col = if cv.is_break { CAM_GREEN } else { accent };
    let (cx, cy) = (box_r.x + box_r.w / 2.0, box_r.y + box_r.h / 2.0);
    let rad = (box_r.w.min(box_r.h) / 2.0 - 1.5).max(3.0);
    p.stroke(&arc(cx, cy, rad, 1.0), 1.8, faint(col, 0x38));
    if cv.fraction > 0.01 {
        p.stroke(&arc(cx, cy, rad, cv.fraction), 1.8, col);
    }
    if cv.paused {
        p.icon(GLYPH_PAUSE, box_r, 6.5, col);
    } else {
        p.circle(cx, cy, 1.8, col);
    }
}

/// Draws glowing camera/microphone indicator dots centered inside `r`, advancing `x`.
pub(super) fn draw_sensor_dots(p: &mut Painter, snap: &PrivacySnapshot, mut x: f32, cy: f32) -> f32 {
    if snap.cam_active() { p.circle(x, cy, 5.2, faint(CAM_GREEN, 0x38)); p.circle(x, cy, 2.8, CAM_GREEN); x += 10.0; }
    if snap.mic_active() { let col = if snap.mic_muted { MIC_MUTED } else { MIC_AMBER }; p.circle(x, cy, 5.2, faint(col, 0x38)); p.circle(x, cy, 2.8, col); x += 10.0; }
    x
}

/// Draws the clickable 1-tap mic mute pill button and records a generous `HitRegion`.
pub(super) fn draw_mute_chip(p: &mut Painter, r: RectF, snap: &PrivacySnapshot, theme: &Theme, hits: &mut Vec<HitRegion>) {
    let col = if snap.mic_muted { MIC_MUTED } else { MIC_AMBER };
    let bg = if snap.mic_muted { faint(MIC_MUTED, 0x34) } else { faint(theme.text, 0x20) };
    p.round_rect(r, r.h / 2.0, bg);
    p.light_as(r, r.h / 2.0);
    p.icon(if snap.mic_muted { GLYPH_MIC_OFF } else { GLYPH_MIC }, r, 10.5, col);
    let hit = RectF { x: r.x - 4.0, y: 0.0, w: r.w + 8.0, h: (r.y + r.h + 8.0).max(30.0) };
    hits.push(HitRegion { rect: hit, action: Action::QuickMicMute, drag: false });
}

/// Renders the closed `Idle` / notification-strip state with optional Privacy & Focus live controls.
pub(super) fn draw_idle_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    dot: Option<StripIndicator>,
    cv: Option<&CountdownView>,
    privacy: Option<&PrivacySnapshot>,
    meeting: Option<&MeetingSnapshot>,
    alarm_active: bool,
    clock_scale: f32,
    hits: &mut Vec<HitRegion>,
) {
    let mut area = full;
    let mut right_end = full.x + full.w;
    let cy = full.y + full.h / 2.0;
    if alarm_active || cv.is_some_and(|c| c.done) {
        let stop_r = RectF { x: right_end - 40.0, y: cy - 9.0, w: 34.0, h: 18.0 };
        draw_alarm_chip(p, stop_r, hits);
        right_end = stop_r.x - 2.0;
        area.w = (right_end - area.x).max(0.0);
    }
    if let Some(cv) = cv.filter(|c| c.focus) {
        let ring_r = RectF { x: full.x + 8.0, y: cy - 8.0, w: 16.0, h: 16.0 };
        draw_mini_ring(p, ring_r, cv, theme.accent);
        hits.push(HitRegion { rect: RectF { x: full.x + 4.0, y: full.y, w: (full.w * 0.5).max(32.0), h: full.h }, action: Action::Widget(WidgetAction::PauseOrGoOn), drag: false });
        area.x += 18.0;
        area.w = (right_end - area.x).max(0.0);
    }
    if let (Some(ms), Some(snap)) = (meeting, privacy) {
        right_end = super::meeting_loop::draw_meeting_strip(p, ms, snap, theme, right_end, cy, hits);
        area.w = (right_end - area.x).max(0.0);
    } else if let Some(snap) = privacy.filter(|s| s.any_active()) {
        let mute_r = RectF { x: right_end - 26.0, y: cy - 9.0, w: 20.0, h: 18.0 };
        draw_mute_chip(p, mute_r, snap, theme, hits);
        let dots_w = (if snap.cam_active() { 10.0 } else { 0.0 }) + (if snap.mic_active() { 10.0 } else { 0.0 });
        draw_sensor_dots(p, snap, mute_r.x - dots_w + 2.0, cy);
        right_end = mute_r.x - dots_w - 6.0;
        area.w = (right_end - area.x).max(0.0);
    }
    let label = cv.map(|c| c.label.clone()).or_else(|| privacy.filter(|s| s.any_active()).and_then(|s| s.active_app().map(str::to_string)));
    draw_idle(p, area, theme, dot, label, clock_scale);
}

/// Renders collapsed pill when no media is playing: left Focus ring + countdown, right Privacy & notifications.
pub(super) fn draw_collapsed_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    indicators: &[StripIndicator],
    cv: Option<&CountdownView>,
    privacy: Option<&PrivacySnapshot>,
    meeting: Option<&MeetingSnapshot>,
    alarm_active: bool,
    hits: &mut Vec<HitRegion>,
) {
    let cy = full.y + full.h / 2.0;
    let mut right_edge = full.x + full.w - 12.0;
    if alarm_active || cv.is_some_and(|c| c.done) {
        let stop_r = RectF { x: right_edge - 34.0, y: cy - 9.0, w: 34.0, h: 18.0 };
        draw_alarm_chip(p, stop_r, hits);
        right_edge = stop_r.x - 4.0;
    }
    if let (Some(ms), Some(snap)) = (meeting, privacy) {
        right_edge = super::meeting_loop::draw_meeting_strip(p, ms, snap, theme, right_edge, cy, hits);
    } else if let Some(snap) = privacy.filter(|s| s.any_active()) {
        let mute_r = RectF { x: right_edge - 20.0, y: cy - 9.0, w: 20.0, h: 18.0 };
        draw_mute_chip(p, mute_r, snap, theme, hits);
        let dots_w = (if snap.cam_active() { 10.0 } else { 0.0 }) + (if snap.mic_active() { 10.0 } else { 0.0 });
        draw_sensor_dots(p, snap, mute_r.x - dots_w + 2.0, cy);
        right_edge = mute_r.x - dots_w - 6.0;
    }
    let widths: Vec<f32> = indicators.iter().map(|i| indicator_width(p, i, 16.0).max(16.0)).collect();
    let ind_w: f32 = widths.iter().sum();
    let mut ix = right_edge - ind_w;
    for (ind, w) in indicators.iter().zip(widths) {
        draw_indicator(p, ind, RectF { x: ix, y: 0.0, w, h: full.h }, 11.0, theme.accent);
        ix += w;
    }
    if let Some(cv) = cv {
        let ring_r = RectF { x: full.x + 10.0, y: cy - 8.0, w: 16.0, h: 16.0 };
        draw_mini_ring(p, ring_r, cv, theme.accent);
        let txt_x = ring_r.x + ring_r.w + 6.0;
        let txt_w = (right_edge - ind_w - txt_x - 4.0).max(0.0);
        let col = if cv.is_break { CAM_GREEN } else { theme.accent };
        p.text(&cv.label, RectF { x: txt_x, y: full.y, w: txt_w, h: full.h }, &TextStyle { size: 11.5, weight: 600, color: col, mono: true, ..TextStyle::default() });
        hits.push(HitRegion { rect: RectF { x: full.x + 6.0, y: full.y, w: (txt_x - full.x + txt_w).min(full.w * 0.55), h: full.h }, action: Action::Widget(WidgetAction::PauseOrGoOn), drag: false });
    } else if let Some(summary) = privacy.and_then(PrivacySnapshot::summary) {
        let w = (right_edge - ind_w - full.x - 14.0).max(0.0);
        p.text(&summary, RectF { x: full.x + 12.0, y: full.y, w, h: full.h }, &TextStyle { size: 11.0, weight: 600, color: theme.text, ..TextStyle::default() });
    }
}

/// Renders live media strip plus compact right-edge Quick Mute / Privacy dot & Focus ring.
pub(super) fn draw_music_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    l: &Live,
    size: SizeClass,
    clock_on: bool,
    dot: Option<StripIndicator>,
    cv: Option<&CountdownView>,
    privacy: Option<&PrivacySnapshot>,
    meeting: Option<&MeetingSnapshot>,
    alarm_active: bool,
    hits: &mut Vec<HitRegion>,
) {
    let art_r = RectF { x: full.x + LIVE_PAD, y: (full.h - LIVE_ART) / 2.0, w: LIVE_ART, h: LIVE_ART };
    match &l.art {
        Some(bmp) => p.image(bmp, art_r, 7.0),
        None => p.icon('\u{E8D6}', art_r, 13.0, l.color),
    }
    let cy = full.y + full.h / 2.0;
    let mut right_edge = full.x + full.w - LIVE_PAD - 4.0 - LIVE_BARS_W - 6.0;
    if alarm_active || cv.is_some_and(|c| c.done) {
        let stop_r = RectF { x: right_edge - 34.0, y: cy - 9.0, w: 34.0, h: 18.0 };
        draw_alarm_chip(p, stop_r, hits);
        right_edge = stop_r.x - 4.0;
    }
    if let (Some(ms), Some(snap)) = (meeting, privacy) {
        right_edge = super::meeting_loop::draw_meeting_strip(p, ms, snap, theme, right_edge, cy, hits);
    } else if let Some(snap) = privacy.filter(|s| s.any_active()) {
        let mute_r = RectF { x: right_edge - 20.0, y: cy - 9.0, w: 20.0, h: 18.0 };
        draw_mute_chip(p, mute_r, snap, theme, hits);
        let dot_col = if snap.cam_active() { CAM_GREEN } else if snap.mic_muted { MIC_MUTED } else { MIC_AMBER };
        p.circle(art_r.x + art_r.w - 2.0, art_r.y + 2.0, 3.0, dot_col);
        right_edge = mute_r.x - 4.0;
    }
    if let Some(cv) = cv.filter(|c| c.focus) {
        let ring_r = RectF { x: right_edge - 16.0, y: cy - 8.0, w: 16.0, h: 16.0 };
        draw_mini_ring(p, ring_r, cv, theme.accent);
        hits.push(HitRegion { rect: ring_r, action: Action::Widget(WidgetAction::PauseOrGoOn), drag: false });
        right_edge = ring_r.x - 4.0;
    }
    let mut mid = live_title_area(full);
    mid.w = mid.w.min((right_edge - mid.x).max(0.0));
    match live_middle(size, clock_on) {
        LiveMiddle::Title => draw_live_title(p, mid, l, theme),
        LiveMiddle::Clock => draw_idle(p, mid, theme, dot, cv.map(|c| c.label.clone()), 1.0),
        LiveMiddle::Empty => {}
    }
    let _ = Align::Center;
}

impl App {
    pub(super) fn privacy_active(&self) -> bool {
        self.cfg.current.island.privacy_bar && self.privacy.any_active()
    }

    pub(super) fn focus_active(&self) -> bool {
        self.panels.iter().any(|p| p.countdown_view().is_some())
            || self.eyecare_countdown().is_some()
            || (self.cfg.current.island.pill_downloads && !self.suite.dl_dismissed && self.suite.download.is_some())
    }

    pub(super) fn has_closed_controls(&self) -> bool {
        self.size != SizeClass::Expanded && !self.hits.is_empty()
    }

    pub(super) fn handle_closed_click(&mut self, lparam: LPARAM) -> bool {
        let (x, y) = self.dip_from_lparam(lparam);
        let Some(action) = hit_test(&self.hits, x, y).map(|h| h.action.clone()) else {
            return false;
        };
        match action {
            Action::QuickMicMute => {
                if let Ok(a) = Audio::new() {
                    let cur = a.mic_muted().unwrap_or(self.privacy.mic_muted);
                    let next = !cur;
                    if a.set_mic_mute(next).is_ok() {
                        let actual = a.mic_muted().unwrap_or(next);
                        self.privacy.mic_muted = actual;
                        let ev = AppEvent::MicMuted(actual);
                        taskbar::on_event(&ev);
                        self.route_to_panels(&ev);
                        self.redraw();
                    }
                }
                true
            }
            Action::MeetingCycleOutput => {
                self.cycle_meeting_output();
                true
            }
            Action::StopAlarm => {
                self.stop_all_alarms();
                true
            }
            Action::Widget(_) | Action::Vitals(_) => {
                let pid = if matches!(action, Action::Widget(_)) { PanelId::Widgets } else { PanelId::Vitals };
                let stop_hit = matches!(action, Action::Widget(WidgetAction::Stop));
                let hwnd = self.tx.hwnd();
                let Some(p) = self.panels.iter_mut().find(|p| p.id() == pid) else { return false };
                p.on_action(&action, &mut Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev });
                if stop_hit { self.on_widget_stop(); } else { self.redraw(); }
                true
            }
            Action::DownloadOpen(_) | Action::DownloadDismiss | Action::Note(_) => self.handle_suite_pill_click(&action),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presence::{closed_click_through, rest_size, unseen};
    use crate::config::{Idle, OpenOn};

    #[test]
    fn active_privacy_emits_quick_mute_hit_and_unhides_hidden_idle_pill() {
        let snap = PrivacySnapshot { cam_apps: vec!["Camera".into()], mic_apps: vec!["Chrome".into()], mic_muted: false };
        let theme = Theme::default();
        let mut hits = Vec::new();
        crate::ui::painter::shot::clear("privacy_idle_test", 148, 30, |p| {
            draw_idle_pill(p, RectF { x: 0.0, y: 0.0, w: 148.0, h: 30.0 }, &theme, None, None, Some(&snap), None, false, 1.0, &mut hits);
        });
        assert!(hits.iter().any(|h| matches!(h.action, Action::QuickMicMute)));
        assert!(!closed_click_through(OpenOn::Hover, !hits.is_empty(), false));
        assert!(unseen(rest_size(crate::presence::Presence::Normal, false, Idle::Hidden, false, false), false, Idle::Hidden));
    }
}
