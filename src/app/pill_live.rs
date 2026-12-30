//! Closed-pill Live Activity rendering and direct click dispatch:
//! Pomodoro Focus countdown ring and alarm stop chip.

use windows::Win32::Foundation::LPARAM;

use crate::config::{Rgba, Theme};
use crate::i18n::tr;
use crate::layout::{RectF, SizeClass};
use crate::panels::{CountdownView, Ctx, PanelId, StripIndicator};
use crate::ui::hit::{Action, HitRegion, hit_test};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::WidgetAction;
use crate::widgets::timer_card::arc;

use super::App;
use super::constants::{LIVE_ART, LIVE_BARS_W, LIVE_PAD};
use super::live_draw::{draw_idle, draw_indicator, draw_live_title, indicator_width, live_middle, live_title_area, LiveMiddle};
use crate::panels::Live;

pub(super) const CAM_GREEN: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);
const MIC_MUTED: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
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

/// Renders the closed `Idle` / notification-strip state with optional Focus live controls.
pub(super) fn draw_idle_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    dot: Option<StripIndicator>,
    cv: Option<&CountdownView>,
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
    let label = cv.map(|c| c.label.clone());
    draw_idle(p, area, theme, dot, label, clock_scale);
}

/// Renders collapsed pill when no media is playing: left Focus ring + countdown, right notifications.
pub(super) fn draw_collapsed_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    indicators: &[StripIndicator],
    cv: Option<&CountdownView>,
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
    }
}

/// Renders live media strip plus compact right-edge Focus ring.
pub(super) fn draw_music_pill(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    l: &Live,
    size: SizeClass,
    clock_on: bool,
    dot: Option<StripIndicator>,
    cv: Option<&CountdownView>,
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
    fn alarm_chip_emits_stop_hit_and_unhides_hidden_idle_pill() {
        let theme = Theme::default();
        let mut hits = Vec::new();
        crate::ui::painter::shot::clear("alarm_idle_test", 148, 30, |p| {
            draw_idle_pill(p, RectF { x: 0.0, y: 0.0, w: 148.0, h: 30.0 }, &theme, None, None, true, 1.0, &mut hits);
        });
        assert!(hits.iter().any(|h| matches!(h.action, Action::StopAlarm)));
        assert!(!closed_click_through(OpenOn::Hover, !hits.is_empty(), false));
        assert!(unseen(rest_size(crate::presence::Presence::Normal, false, Idle::Hidden, false, false), false, Idle::Hidden));
    }
}
