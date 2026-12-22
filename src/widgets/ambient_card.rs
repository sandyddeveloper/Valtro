//! Compact Direct2D soundscape mixer card for the Widgets tab using Segoe MDL2
//! icons only (zero emojis), with Play/Pause, Focus/Weather sync chips, and
//! 4 sleek horizontal layer sliders.

use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::sound::ambient::{AmbientState, Layer};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, draw_tile_surface, faint, text_style};

const GLYPH_HEADPHONE: char = '\u{E7F6}';
const GLYPH_PLAY: char = '\u{E768}';
const GLYPH_PAUSE: char = '\u{E769}';
const GLYPH_FOCUS: char = '\u{E708}';
const GLYPH_WEATHER: char = '\u{E753}';
const GLYPH_WIND: char = '\u{E9CA}';
const GLYPH_LOFI: char = '\u{E8D6}';
const GLYPH_BROWN: char = '\u{E767}';

/// User actions emitted by `draw_ambient_card` (wired into `Action::Ambient`).
#[derive(Clone, Debug, PartialEq)]
pub enum AmbientAction {
    TogglePlay,
    ToggleFocusSync,
    ToggleWeatherSync,
    SetLayer(usize, u8),
}

fn layer_glyph(layer: Layer) -> char {
    match layer {
        Layer::Rain => GLYPH_WEATHER,
        Layer::Wind => GLYPH_WIND,
        Layer::LofiHum => GLYPH_LOFI,
        Layer::BrownNoise => GLYPH_BROWN,
    }
}

fn contrast_on(c: Rgba) -> Rgba {
    let luma = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if luma > 145.0 { Rgba(0x0E, 0x13, 0x17, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

/// Converts a pointer X coordinate inside `track` to a clamped `0..=100` volume percentage.
pub fn slider_volume_from_x(track: RectF, x: f32) -> u8 {
    if track.w <= 0.0 {
        return 0;
    }
    (((x - track.x) / track.w).clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Renders the compact Ambient Audio / Focus Soundscape Mixer card.
/// For slider hit regions, the emitted `AmbientAction::SetLayer(idx, current_vol)` carries
/// the track `RectF` so callers can compute the dragged level via `slider_volume_from_x`.
pub fn draw_ambient_card(
    p: &mut Painter,
    rect: RectF,
    state: &AmbientState,
    hits: &mut Vec<(RectF, AmbientAction)>,
) {
    let theme = p.theme.clone();
    let inner = draw_tile_surface(p, rect);

    // Header: icon + title + Play/Pause button.
    let head_h = 22.0;
    let icon_col = if state.enabled { theme.accent } else { theme.subtext };
    p.icon(GLYPH_HEADPHONE, RectF { x: inner.x, y: inner.y, w: 16.0, h: head_h }, 12.0, icon_col);
    p.text(
        tr("Soundscape"),
        RectF { x: inner.x + 20.0, y: inner.y, w: (inner.w - 48.0).max(20.0), h: head_h },
        &text_style(12.0, 600, theme.text),
    );
    let play_r = RectF { x: inner.x + inner.w - 24.0, y: inner.y, w: 24.0, h: head_h };
    let play_bg = if state.enabled { faint(theme.accent, 0xD8) } else { faint(theme.text, BUTTON_ALPHA) };
    let play_fg = if state.enabled { contrast_on(theme.accent) } else { theme.text };
    p.round_rect(play_r, head_h / 2.0, play_bg);
    p.light_as(play_r, head_h / 2.0);
    p.icon(if state.enabled { GLYPH_PAUSE } else { GLYPH_PLAY }, play_r, 10.5, play_fg);
    hits.push((play_r, AmbientAction::TogglePlay));

    // Sync chips: Focus + Weather.
    let chip_y = inner.y + head_h + 6.0;
    let chip_h = 20.0;
    let chip_gap = 6.0;
    let chip_w = ((inner.w - chip_gap) / 2.0).max(40.0);
    let chips = [
        (GLYPH_FOCUS, tr("Focus"), state.sync_focus, AmbientAction::ToggleFocusSync),
        (GLYPH_WEATHER, tr("Weather"), state.sync_weather, AmbientAction::ToggleWeatherSync),
    ];
    for (i, (glyph, label, active, action)) in chips.into_iter().enumerate() {
        let cr = RectF { x: inner.x + i as f32 * (chip_w + chip_gap), y: chip_y, w: chip_w, h: chip_h };
        let bg = if active { faint(theme.accent, 0x36) } else { faint(theme.text, BUTTON_ALPHA) };
        let fg = if active { theme.accent } else { theme.subtext };
        p.round_rect(cr, 10.0, bg);
        if active {
            p.round_rect_stroke(cr, 10.0, 1.0, faint(theme.accent, 0x90));
        }
        p.light_as(cr, 10.0);
        p.icon(glyph, RectF { x: cr.x + 6.0, y: cr.y, w: 12.0, h: chip_h }, 9.5, fg);
        p.text(label, RectF { x: cr.x + 20.0, y: cr.y, w: (cr.w - 24.0).max(10.0), h: chip_h }, &text_style(10.0, 600, fg));
        hits.push((cr, action));
    }

    // 4 horizontal layer sliders.
    let rows_top = chip_y + chip_h + 8.0;
    let avail_h = (inner.y + inner.h - rows_top).max(48.0);
    let row_h = (avail_h / 4.0).min(24.0);
    let label_w = (inner.w * 0.36).clamp(52.0, 82.0);
    let pct_w = 30.0;
    let track_x = inner.x + 18.0 + label_w;
    let track_w = (inner.x + inner.w - pct_w - track_x - 4.0).max(28.0);
    let right_style = TextStyle { align: Align::Right, mono: true, ..text_style(9.5, 400, theme.subtext) };

    for layer in Layer::ALL {
        let idx = layer.index();
        let vol = state.layers[idx].min(100);
        let y = rows_top + idx as f32 * row_h;
        let active = state.enabled && vol > 0;
        let tint = if active { theme.accent } else { faint(theme.subtext, 0x9A) };
        p.icon(layer_glyph(layer), RectF { x: inner.x, y, w: 14.0, h: row_h }, 10.0, tint);
        p.text(
            tr(layer.key_label()),
            RectF { x: inner.x + 18.0, y, w: label_w - 4.0, h: row_h },
            &text_style(10.0, if active { 600 } else { 400 }, if active { theme.text } else { theme.subtext }),
        );
        let track = RectF { x: track_x, y: y + (row_h - 14.0) / 2.0, w: track_w, h: 14.0 };
        p.slider(track, f32::from(vol) / 100.0, if active { theme.accent } else { faint(theme.subtext, 0x70) });
        p.text(&format!("{vol}%"), RectF { x: inner.x + inner.w - pct_w, y, w: pct_w, h: row_h }, &right_style);
        hits.push((track, AmbientAction::SetLayer(idx, vol)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_volume_clamps_within_track_bounds() {
        let track = RectF { x: 100.0, y: 0.0, w: 80.0, h: 14.0 };
        assert_eq!(slider_volume_from_x(track, 50.0), 0);
        assert_eq!(slider_volume_from_x(track, 100.0), 0);
        assert_eq!(slider_volume_from_x(track, 140.0), 50);
        assert_eq!(slider_volume_from_x(track, 180.0), 100);
        assert_eq!(slider_volume_from_x(track, 260.0), 100);
    }
}
