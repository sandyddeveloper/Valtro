//! Compact closed-pill System Vitals HUD chip (`FPS · Heat` or active `Cooldown` badge).

use crate::config::{Rgba, Theme};
use crate::layout::{RectF, SizeClass};
use crate::panels::VitalsHud;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::vitals::actions::VitalsAction;

const C_COOL: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_WARM: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);
const C_HOT: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);

fn badge_text(h: &VitalsHud) -> String {
    if h.cooling {
        match h.temp_c {
            Some(t) => format!("❄ {t:.0}°→{}°", h.target_c),
            None => "❄ Cool".into(),
        }
    } else {
        match h.temp_c {
            Some(t) => format!("{} {}°", h.fps, t.round() as u32),
            None => format!("{} FPS", h.fps),
        }
    }
}

fn badge_style(temp_c: Option<f32>) -> TextStyle {
    let color = match temp_c {
        Some(t) if t >= 85.0 => C_HOT,
        Some(t) if t >= 70.0 => C_WARM,
        _ => C_COOL,
    };
    TextStyle { size: 9.5, weight: 600, color, mono: true, align: Align::Center, ..TextStyle::default() }
}

/// Natural horizontal space reserved on the pill (`6dp right + badge_w + 4dp gap`).
pub(super) fn vitals_badge_reserve(measure: impl Fn(&str, &TextStyle) -> f32, size: SizeClass, hud: Option<&VitalsHud>, has_other: bool) -> f32 {
    let Some(h) = hud else { return 0.0 };
    if !matches!(size, SizeClass::Idle | SizeClass::Collapsed) || has_other {
        return 0.0;
    }
    let st = badge_style(h.temp_c);
    (measure(&badge_text(h), &st).ceil() + 12.0).max(32.0) + 10.0
}

/// Draws the compact FPS & Heat (or Cooling target) chip on `Idle`/`Collapsed` pills and returns the remaining left rect.
pub(super) fn draw_closed_vitals_badge(
    p: &mut Painter,
    full: RectF,
    size: SizeClass,
    theme: &Theme,
    hud: Option<&VitalsHud>,
    has_other: bool,
    hits: &mut Vec<HitRegion>,
) -> RectF {
    let Some(h) = hud else { return full };
    if !matches!(size, SizeClass::Idle | SizeClass::Collapsed) || has_other {
        return full;
    }
    let text = badge_text(h);
    let st = badge_style(h.temp_c);
    let w = (p.text_width(&text, &st).ceil() + 12.0).clamp(32.0, (full.w - 40.0).max(32.0));
    let cy = full.y + full.h / 2.0;
    let r = RectF { x: full.x + full.w - w - 6.0, y: cy - 8.0, w, h: 16.0 };
    p.round_rect(r, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
    p.text(&text, r, &st);
    if h.cooling {
        hits.push(HitRegion { rect: r, action: Action::Vitals(VitalsAction::ToggleCooldown), drag: false });
    }
    RectF { w: (r.x - full.x - 4.0).max(0.0), ..full }
}
