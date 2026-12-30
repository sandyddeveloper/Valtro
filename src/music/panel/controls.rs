//! Transport glyphs, press glow, and per-player/master volume controls.

use windows::Foundation::Numerics::Vector2;

use super::{BUTTON_R, MusicPanel, PRESS_MS, PREV_FROM_RIGHT};
use crate::config::Rgba;
use crate::controls::audio::{AppVolume, Audio};
use crate::layout::RectF;
use crate::log;
use crate::music::MusicAction;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

/// The buttons' column, and their centres from its right edge.
pub(super) const CONTROLS_W: f32 = 156.0;
pub(super) const PLAY_FROM_RIGHT: f32 = 74.0;
const NEXT_FROM_RIGHT: f32 = 22.0;
/// The filled play/pause circle.
pub(super) const PLAY_R: f32 = 23.0;
/// Its light lies under it, so it must be larger to be seen: a ring around it.
const PLAY_LIGHT_R: f32 = PLAY_R + 5.0;
/// The play buttons' centre, from the top of the controls column; the
/// volume row sits under them.
pub(super) const CONTROLS_CY: f32 = 34.0;
pub(super) const ON_ACCENT: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);
/// One wheel detent (`120`) moves the music volume by 2% (matching `taskbar::VOLUME_PER_NOTCH`).
const VOLUME_WHEEL_STEP: f32 = 0.02;

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

/// A filled polygon with softly rounded corners.
fn soft(p: &mut Painter, pts: &[Vector2], c: Rgba) {
    p.fill_polygon(pts, c);
    let mut ring = pts.to_vec();
    ring.push(pts[0]);
    p.stroke(&ring, 2.5, c);
}

fn play_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    soft(p, &[v(cx - s * 0.36, cy - s * 0.5), v(cx + s * 0.5, cy), v(cx - s * 0.36, cy + s * 0.5)], c);
}

fn pause_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let w = s * 0.3;
    for x in [cx - s * 0.12 - w, cx + s * 0.12] {
        p.round_rect(RectF { x, y: cy - s * 0.5, w, h: s }, 2.5, c);
    }
}

/// Where the flat sides of the two skip triangles, each `w` wide, go. A
/// triangle is heavier at its flat side, so it is their weight that is centred
/// on `cx`: with their edges centred they look off in the round light.
pub(super) fn skip_sides(cx: f32, w: f32, dir: f32) -> [f32; 2] {
    let first = cx - dir * w * 5.0 / 6.0;
    [first, first + dir * w]
}

/// Two triangles pointing right (`dir` = 1) or left (`dir` = -1).
fn skip_glyph(p: &mut Painter, cx: f32, cy: f32, s: f32, dir: f32, c: Rgba) {
    let w = s * 0.5;
    let h = s * 0.62;
    for x0 in skip_sides(cx, w, dir) {
        soft(p, &[v(x0, cy - h / 2.0), v(x0 + dir * w, cy), v(x0, cy + h / 2.0)], c);
    }
}

/// The pressed button's glow strength, 1 at the press down to nothing.
pub(super) fn press_glow(age_ms: u64) -> Option<f32> {
    (age_ms < PRESS_MS).then(|| 1.0 - age_ms as f32 / PRESS_MS as f32)
}

/// Dark on a light colour, white on a dark one: what reads on `c`.
pub(super) fn ink_on(c: Rgba) -> Rgba {
    let lum = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if lum >= 140.0 { ON_ACCENT } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

/// Previous, play/pause (a filled circle in the accent) and next, at the
/// right of `r`.
pub(super) fn draw_controls(
    p: &mut Painter,
    r: RectF,
    playing: bool,
    accent: Rgba,
    glow: Option<(MusicAction, f32)>,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let c = theme.text;
    let cy = r.y + CONTROLS_CY;
    let right = r.x + r.w;
    let (prev, play, next) = (right - PREV_FROM_RIGHT, right - PLAY_FROM_RIGHT, right - NEXT_FROM_RIGHT);
    if let Some((a, k)) = glow {
        let x = match a {
            MusicAction::Prev => Some(prev),
            MusicAction::PlayPause => Some(play),
            MusicAction::Next => Some(next),
            MusicAction::Seek(_) | MusicAction::ToggleShuffle | MusicAction::CycleRepeat | MusicAction::ToggleSearch | MusicAction::CloseSearch => None,
        };
        if let Some(x) = x {
            let alpha = (k * 64.0) as u8;
            let grow = BUTTON_R * (0.9 + 0.35 * (1.0 - k));
            p.circle(x, cy, grow, Rgba(theme.text.0, theme.text.1, theme.text.2, alpha));
        }
    }
    skip_glyph(p, prev, cy, 18.0, -1.0, c);
    p.circle(play, cy, PLAY_R, accent);
    let ink = ink_on(accent);
    if playing {
        pause_glyph(p, play, cy, 18.0, ink);
    } else {
        play_glyph(p, play + 2.0, cy, 18.0, ink);
    }
    skip_glyph(p, next, cy, 18.0, 1.0, c);
    for (x, a) in [(prev, MusicAction::Prev), (play, MusicAction::PlayPause), (next, MusicAction::Next)] {
        let radius = if a == MusicAction::PlayPause { PLAY_LIGHT_R } else { BUTTON_R };
        let rect = RectF { x: x - radius, y: cy - radius, w: 2.0 * radius, h: 2.0 * radius };
        p.light_as(rect, radius);
        hits.push(HitRegion { rect, action: Action::Music(a), drag: false });
    }
}

/// The audio row of the player behind a media session, matched by program
/// name: the session's AppUserModelID names it ("Spotify.exe", "Chrome",
/// "SpotifyAB.SpotifyMusic_...!Spotify"), while a row's key is its exe path.
/// None when nothing matches, and the caller keeps the master volume.
pub(super) fn player_row<'a>(apps: &'a [AppVolume], app_id: &str) -> Option<&'a AppVolume> {
    let id = app_id.to_ascii_lowercase();
    // Firefox publishes a hash of its install path instead of its name.
    let id = if id == "308046b0af4a39cb" { "firefox".to_string() } else { id };
    let tokens: Vec<&str> = id.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    apps.iter().find(|a| {
        let exe = a.key.rsplit(['\\', '/']).next().unwrap_or(&a.key).to_ascii_lowercase();
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        !stem.is_empty() && tokens.iter().any(|t| *t == stem || (stem.len() >= 4 && t.starts_with(stem)))
    })
}

pub(super) fn step_volume(current: f32, delta: i32) -> f32 {
    (current + (delta as f32 / 120.0) * VOLUME_WHEEL_STEP).clamp(0.0, 1.0)
}

impl MusicPanel {
    /// Re-reads the default speaker (it may have changed) and the volume
    /// row: the followed player's own level when its session is found, so
    /// the slider moves that player and not everything; else the master.
    pub(super) fn refresh_volume(&mut self) {
        self.audio = Audio::new().ok();
        self.volume_key = None;
        self.volume = self.audio.as_ref().and_then(Audio::volume);
        let row = match (&self.audio, &self.snap) {
            (Some(audio), Some(snap)) => player_row(&audio.apps(), &snap.app_id).map(|r| (r.level, r.muted, r.key.clone())),
            _ => None,
        };
        if let Some((level, muted, key)) = row {
            self.volume = Some((level, muted));
            self.volume_key = Some(key);
        }
    }

    /// The volume row under the play buttons: a mute button and a bar.
    pub(super) fn draw_volume(&mut self, p: &mut Painter, r: RectF, accent: Rgba, hits: &mut Vec<HitRegion>) {
        let Some((level, muted)) = self.volume else {
            self.volume_bar = None;
            self.over_volume = false;
            return;
        };
        let theme = p.theme.clone();
        let y = r.y + r.h - 10.0;
        let icon = RectF { x: r.x + 4.0, y: y - 10.0, w: 20.0, h: 20.0 };
        p.icon(crate::controls::panel::volume_glyph(level, muted), icon, 12.0, theme.subtext);
        hits.push(HitRegion { rect: icon, action: Action::ToggleMute, drag: false });
        let x = icon.x + icon.w + 8.0;
        let bar = RectF { x, y: y - 6.0, w: r.x + r.w - 10.0 - x, h: 12.0 };
        p.slider(bar, level, if muted { theme.subtext } else { accent });
        // A taller grab area than the bar; x and width must match the bar.
        let grab = RectF { y: bar.y - 5.0, h: bar.h + 10.0, ..bar };
        self.volume_bar = Some(grab);
        hits.push(HitRegion { rect: grab, action: Action::VolumeBar, drag: true });
    }

    pub(super) fn apply_volume(&mut self, f: f32) {
        let f = f.clamp(0.0, 1.0);
        if let Some(a) = &self.audio {
            let done = match &self.volume_key {
                Some(key) => a.set_app_volume(key, f),
                None => a.set_volume(f),
            };
            if let Err(e) = done {
                log::debug(&format!("music volume: {e}"));
            }
        }
        if let Some(v) = &mut self.volume {
            v.0 = f;
            if f > 0.0 {
                v.1 = false;
            }
        }
    }

    pub(super) fn toggle_mute(&mut self) {
        if let (Some(a), Some(v)) = (&self.audio, &mut self.volume) {
            let m = !v.1;
            let done = match &self.volume_key {
                Some(key) => a.set_app_mute(key, m),
                None => a.set_speaker_mute(m),
            };
            match done {
                Ok(()) => v.1 = m,
                Err(e) => log::debug(&format!("music mute: {e}")),
            }
        }
    }
}

pub(super) fn draw_spotify_search(p: &mut Painter, r: RectF, field: &crate::ui::field::Field, accent: Rgba, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, r.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
    p.round_rect_stroke(r, r.h / 2.0, 1.0, Rgba(accent.0, accent.1, accent.2, 0x60));
    let icon_r = RectF { x: r.x + 8.0, y: r.y, w: 18.0, h: r.h };
    p.icon('\u{E721}', icon_r, 12.0, accent);
    let close_r = RectF { x: r.x + r.w - 26.0, y: r.y + 2.0, w: 24.0, h: r.h - 4.0 };
    p.icon('\u{E711}', close_r, 10.0, theme.subtext);
    hits.push(HitRegion { rect: close_r, action: Action::Music(MusicAction::CloseSearch), drag: false });
    let text_r = RectF { x: icon_r.x + icon_r.w + 6.0, y: r.y, w: (close_r.x - (icon_r.x + icon_r.w + 8.0)).max(20.0), h: r.h };
    field.draw(p, text_r, crate::i18n::tr("Search Spotify…"), 12.0);
}
