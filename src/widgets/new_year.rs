//! Desktop top-right Pure Frosted Glass Option B ("Orbital Starlight Ring & Aurora") New Year 2027 widget.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::HWND;

use crate::config::{Config, Rgba};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::snow::WinterSnow;
use crate::ui::painter::{Align, TextCache, TextStyle, draw_on};
use crate::widgets::timer_card::arc;

pub(super) const CARD_W: f32 = 348.0;
pub(super) const CARD_H: f32 = 126.0;
pub(super) const TIMER_TICK: usize = 71;
pub(super) const ANIM_MS: u32 = 16;

const GOLD: Rgba = Rgba(0xFF, 0xD7, 0x6A, 0xFF);
const VIOLET: Rgba = Rgba(0xA8, 0x55, 0xF7, 0xFF);
const ROSE: Rgba = Rgba(0xF4, 0x72, 0xB6, 0xFF);

const MOTIVATIONS: &[&str] = &[
    "New chapter, calm mind, bold dreams ahead.",
    "Keep the best memories. Make 2027 unforgettable.",
    "Every small win today builds tomorrow's story.",
    "Leave the noise behind — carry the joy forward.",
];

#[derive(Clone, Debug, PartialEq)]
pub struct NewYearState {
    pub year: i32,
    pub celebrated: bool,
    pub countdown: String,
    pub subtitle: String,
    pub progress: f32,
}

pub fn is_season(now: NaiveDateTime) -> bool {
    let (m, d) = (now.month(), now.day());
    (m == 12 && d >= 28) || (m == 1 && d <= 2)
}

pub fn state_at(now: NaiveDateTime) -> NewYearState {
    let y = now.year();
    if now.month() == 1 && now.day() <= 2 {
        return NewYearState {
            year: y,
            celebrated: true,
            countdown: format!("HAPPY {y}!"),
            subtitle: tr("Wishing you a bright year ahead").into(),
            progress: 1.0,
        };
    }
    let next_y = y + 1;
    let target = NaiveDate::from_ymd_opt(next_y, 1, 1).unwrap_or(now.date()).and_time(NaiveTime::MIN);
    let secs = (target - now).num_seconds().max(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (hrs, mins, s) = (rem / 3_600, (rem % 3_600) / 60, rem % 60);
    let countdown = if days > 0 { format!("{days:02}d {hrs:02}:{mins:02}:{s:02}") } else { format!("{hrs:02}:{mins:02}:{s:02}") };
    let progress = (1.0 - (secs as f32 / (4.0 * 86_400.0))).clamp(0.18, 1.0);
    NewYearState { year: next_y, celebrated: false, countdown, subtitle: format!("{next_y}"), progress }
}

pub(super) struct NewYearHost {
    pub hwnd: HWND,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub rect: RectI,
    pub close_rect: RectF,
    pub hover_close: bool,
    pub visible: bool,
}

impl NewYearHost {
    pub(super) fn target_rect(&self) -> RectI {
        let s = self.monitor.scale.max(1.0);
        let wa = super::new_year_wnd::work_area_for(self.monitor.rect);
        let (w, h) = ((CARD_W * s).round() as i32, (CARD_H * s).round() as i32);
        let margin = (18.0 * s).round() as i32;
        let left = (wa.right - w - margin).max(wa.left + 8);
        let top = (wa.top + margin).min((wa.bottom - h - 8).max(wa.top + 8));
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub(super) fn redraw(&mut self) {
        if !self.visible { return; }
        let s = self.monitor.scale.max(1.0);
        let theme = self.cfg.active_theme();
        let full = RectF { x: 0.0, y: 0.0, w: CARD_W, h: CARD_H };
        let st = state_at(Local::now().naive_local());
        let ms = WinterSnow::now_ms();
        let t = ms as f32 / 1000.0;
        let quote = MOTIVATIONS[((ms / 12_000) as usize) % MOTIVATIONS.len()];
        let hov = self.hover_close;
        let mut close_out = RectF::default();

        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, theme, s, |p| {
            // 1. Pure translucent frosted glass with a whisper-soft aurora wash (HostBackdrop shows through)
            p.fill_gradient_round_rect(
                full,
                18.0,
                Vector2 { x: 0.0, y: 0.0 },
                Vector2 { x: CARD_W, y: CARD_H },
                &[
                    (0.0, Rgba(0x10, 0x12, 0x1E, 0x28)),
                    (0.6, Rgba(VIOLET.0, VIOLET.1, VIOLET.2, 0x14)),
                    (1.0, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x18)),
                ],
            );
            p.push_clip(full);

            // 2. Smooth 72-segment flowing Gold-to-Violet Aurora Wave
            const N: usize = 72;
            let mut center = Vec::with_capacity(N + 1);
            let mut upper = Vec::with_capacity(N + 1);
            let mut lower = Vec::with_capacity(N + 1);
            for i in 0..=N {
                let f = i as f32 / N as f32;
                let x = f * CARD_W;
                let y = 82.0 - f * 28.0 + (t * 0.8 + f * 4.2).sin() * 12.0 + (t * 0.4 - f * 2.0).cos() * 5.0;
                let half = 11.0 + (f * std::f32::consts::PI + t * 0.55).sin().abs() * 8.0;
                center.push(Vector2 { x, y });
                upper.push(Vector2 { x, y: y - half });
                lower.push(Vector2 { x, y: y + half });
            }
            let mut ribbon = upper;
            lower.reverse();
            ribbon.extend(lower);
            p.fill_gradient_polygon(
                &ribbon,
                Vector2 { x: 0.0, y: CARD_H * 0.5 },
                Vector2 { x: CARD_W, y: CARD_H * 0.3 },
                &[
                    (0.0, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x1E)),
                    (0.5, Rgba(ROSE.0, ROSE.1, ROSE.2, 0x1A)),
                    (1.0, Rgba(VIOLET.0, VIOLET.1, VIOLET.2, 0x22)),
                ],
            );
            p.stroke(&center, 6.0, Rgba(VIOLET.0, VIOLET.1, VIOLET.2, 0x12));
            p.stroke(&center, 2.2, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x24));
            p.stroke(&center, 0.9, Rgba(0xFF, 0xF4, 0xD6, 0x48));

            // 3. Soft twinkling starlight bokeh dots
            for i in 0..18 {
                let u0 = ((i as f32) * 0.618_034).fract();
                let u1 = ((i as f32 * 1.381_966).fract() + 0.08).min(0.92);
                let tw = (t * (1.1 + (i % 5) as f32 * 0.32) + i as f32 * 2.1).sin() * 0.5 + 0.5;
                let a = (20.0 + 150.0 * tw * tw) as u8;
                let sx = 12.0 + u0 * (CARD_W - 24.0);
                let sy = 10.0 + u1 * (CARD_H - 20.0);
                let r = 0.55 + 0.75 * tw;
                let col = if i % 3 == 0 { Rgba(GOLD.0, GOLD.1, GOLD.2, a) } else { Rgba(0xFF, 0xFF, 0xFF, a) };
                p.circle(sx, sy, r * 2.2, Rgba(col.0, col.1, col.2, a / 6));
                p.circle(sx, sy, r, col);
            }
            p.pop_clip();

            // Subtle white frosted-glass rim + top sheen
            p.round_rect_stroke(full, 18.0, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));
            p.sheen(full, 18.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF), 0x0C);

            // 4. Left Glowing Orbital Starlight Ring ("2027")
            let (cx, cy, rad) = (64.0, CARD_H * 0.5, 32.0);
            p.stroke(&arc(cx, cy, rad, 1.0), 8.5, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x12));
            p.stroke(&arc(cx, cy, rad, 1.0), 4.5, Rgba(VIOLET.0, VIOLET.1, VIOLET.2, 0x1E));
            p.stroke(&arc(cx, cy, rad, 1.0), 2.0, Rgba(0xFF, 0xFF, 0xFF, 0x28));
            p.stroke(&arc(cx, cy, rad, st.progress), 2.6, Rgba(0xFF, 0xE6, 0x99, 0xEC));
            let orbit = (t * 0.75) % std::f32::consts::TAU;
            let (ox, oy) = (cx + rad * orbit.sin(), cy - rad * orbit.cos());
            p.circle(ox, oy, 4.8, Rgba(GOLD.0, GOLD.1, GOLD.2, 0x42));
            p.circle(ox, oy, 2.0, Rgba(0xFF, 0xFF, 0xFF, 0xF5));
            p.text(&st.subtitle, RectF { x: cx - 30.0, y: cy - 12.0, w: 60.0, h: 24.0 }, &TextStyle { size: 18.0, weight: 700, color: Rgba(0xFF, 0xF5, 0xDC, 0xFA), align: Align::Center, ..TextStyle::default() });

            // 5. Subtle close button + Clean Sans-Serif Countdown + Quote
            close_out = RectF { x: CARD_W - 28.0, y: 10.0, w: 18.0, h: 18.0 };
            if hov { p.round_rect(close_out, 6.0, Rgba(0xFF, 0xFF, 0xFF, 0x22)); }
            p.icon('\u{E711}', close_out, 8.5, Rgba(0xFF, 0xFF, 0xFF, if hov { 0xE8 } else { 0x55 }));

            let rx = 118.0;
            let rw = CARD_W - rx - 18.0;
            let main_col = if st.celebrated { GOLD } else { Rgba(0xFF, 0xFF, 0xFF, 0xFC) };
            p.text(&st.countdown, RectF { x: rx, y: 31.0, w: rw, h: 32.0 }, &TextStyle { size: 24.0, weight: 600, color: main_col, ..TextStyle::default() });
            p.text(quote, RectF { x: rx, y: 67.0, w: rw, h: 38.0 }, &TextStyle { size: 11.5, ellipsis: false, color: Rgba(0xE2, 0xE4, 0xEE, 0xCC), ..TextStyle::default() });
        });
        self.close_rect = close_out;
    }
}

pub use super::new_year_wnd::{on_foreground, shutdown, sync, toggle_force};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_year_countdown_and_celebration_states_work() {
        let dec31 = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(23, 59, 55).unwrap();
        assert!(is_season(dec31));
        let st = state_at(dec31);
        assert!(!st.celebrated);
        assert_eq!(st.year, 2027);
        assert_eq!(st.countdown, "00:00:05");

        let jan1 = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 0, 1).unwrap();
        assert!(is_season(jan1));
        let cel = state_at(jan1);
        assert!(cel.celebrated);
        assert_eq!(cel.countdown, "HAPPY 2027!");
    }
}
