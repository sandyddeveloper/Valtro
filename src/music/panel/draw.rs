//! Rendering routines, seek wave, equalizer badge, and time/app formatting.

use windows::Foundation::Numerics::Vector2;

use super::controls::{CONTROLS_W, draw_controls, draw_spotify_search, ink_on, press_glow};
use super::lyrics_view::{LYRIC_H, draw_lyrics, lyric_note};
use super::{ART, BUTTON_R, FRAME_MS, MusicPanel, PRESS_MS, PREV_FROM_RIGHT, TEXT_GAP, WAVE_PERIOD_MS};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::music::timeline::{estimate_position, steady_position};
use crate::music::{MediaSnapshot, MusicAction, RepeatMode};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const ART_RADIUS: f32 = 16.0;
const GLYPH_MUSIC: char = '\u{E8D6}';
const WAVE_LEN: f32 = 17.0;
const WAVE_AMP: f32 = 3.2;
const SEEK_GAP: f32 = 24.0;
const CHIP_H: f32 = 18.0;
const CHIP_PAD: f32 = 7.0;
/// The badge's bars while paused.
const EQ_REST: f32 = 0.55;
/// The art's glow while playing.
const GLOW_ALPHA: u8 = 0x48;
/// How much the art darkens while paused.
const PAUSED_SHADE: u8 = 0x5C;

/// How often the open panel must redraw: every frame while the wave moves
/// or a press glow fades, otherwise never.
pub(super) fn frame_interval(moving: bool, press_age_ms: Option<u64>) -> Option<u32> {
    let fading = press_age_ms.is_some_and(|a| a <= PRESS_MS);
    (moving || fading).then_some(FRAME_MS)
}

/// Where the travelling wave is at `now_ms`, in radians.
pub(super) fn wave_phase(now_ms: u64) -> f32 {
    (now_ms % WAVE_PERIOD_MS) as f32 / WAVE_PERIOD_MS as f32 * std::f32::consts::TAU
}

/// Where the art, the titles and the buttons go in a row at `top`: the
/// titles end `TEXT_GAP` before the first button, however long they are.
pub(super) fn row_boxes(area: RectF, top: f32) -> (RectF, RectF, RectF) {
    let art = RectF { x: area.x, y: top, w: ART, h: ART };
    let ctl = RectF { x: area.x + area.w - CONTROLS_W, y: top, w: CONTROLS_W, h: ART };
    let tx = art.x + ART + 18.0;
    let first_button = ctl.x + ctl.w - PREV_FROM_RIGHT - BUTTON_R;
    (art, RectF { x: tx, y: top, w: first_button - TEXT_GAP - tx, h: ART }, ctl)
}

/// The three bars on the art's badge (heights, 0.25 to 1): moving with the
/// wave's `phase` while playing, low and still while paused.
pub(super) fn eq_bars(phase: Option<f32>) -> [f32; 3] {
    let Some(ph) = phase else { return [EQ_REST; 3] };
    // Whole multiples of the phase: each bar is back where it was every round.
    [(1.0, 0.0), (2.0, 1.9), (3.0, 4.1)].map(|(k, off): (f32, f32)| 0.25 + 0.75 * (0.5 + 0.5 * (ph * k + off).sin()))
}

/// A small rounded label; returns how wide it is.
fn chip(p: &mut Painter, x: f32, y: f32, label: &str, fg: Rgba, bg: Rgba) -> f32 {
    let st = TextStyle { size: 10.5, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
    let w = p.text_width(label, &st).ceil() + 2.0 * CHIP_PAD;
    let r = RectF { x, y, w, h: CHIP_H };
    p.round_rect(r, CHIP_H / 2.0, bg);
    p.text(label, r, &st);
    w
}

pub(super) fn is_spotify(app_id: &str) -> bool {
    app_id.to_ascii_lowercase().contains("spotify")
}

fn action_chip(p: &mut Painter, x: f32, y: f32, glyph: char, active: bool, accent: Rgba, act: MusicAction, hits: &mut Vec<HitRegion>) -> f32 {
    let theme = p.theme.clone();
    let w = 24.0;
    let r = RectF { x, y: y - 1.0, w, h: CHIP_H + 2.0 };
    let bg = if active {
        Rgba(accent.0, accent.1, accent.2, 0x2E)
    } else {
        Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16)
    };
    let fg = if active { accent } else { theme.subtext };
    p.round_rect(r, r.h / 2.0, bg);
    p.light_as(r, r.h / 2.0);
    p.icon(glyph, r, 10.5, fg);
    hits.push(HitRegion { rect: r, action: Action::Music(act), drag: false });
    w
}

/// Title, artist (in the accent colour), then the app it plays in,
/// pause status, and shuffle / loop / Spotify search chips.
fn draw_titles(
    p: &mut Painter,
    r: RectF,
    s: &MediaSnapshot,
    accent: Rgba,
    playing: bool,
    search_open: bool,
    hits: &mut Vec<HitRegion>,
) {
    let theme = p.theme.clone();
    let mid = r.y + r.h / 2.0;
    let title = TextStyle { size: 18.0, weight: 700, color: theme.text, ..TextStyle::default() };
    let name = if s.title.is_empty() { tr("Unknown title") } else { s.title.as_str() };
    p.text(name, RectF { y: mid - 32.0, h: 26.0, ..r }, &title);
    let artist = TextStyle { size: 13.5, weight: 600, color: accent, ..TextStyle::default() };
    let app = app_name(&s.app_id);
    // Browsers often send no artist: where it plays goes in its place, once.
    let (second, app_chip) = if s.artist.is_empty() { (app.as_str(), None) } else { (s.artist.as_str(), Some(app.as_str())) };
    p.text(second, RectF { y: mid - 5.0, h: 20.0, ..r }, &artist);
    let Rgba(red, green, blue, _) = theme.text;
    let faint = Rgba(red, green, blue, 0x16);
    let mut x = r.x;
    if let Some(app) = app_chip.filter(|a| !a.is_empty()) {
        x += chip(p, x, mid + 19.0, app, theme.subtext, faint) + 6.0;
    }
    if !playing {
        let Rgba(ar, ag, ab, _) = accent;
        x += chip(p, x, mid + 19.0, tr("Paused"), accent, Rgba(ar, ag, ab, 0x26)) + 6.0;
    }
    let spotify = is_spotify(&s.app_id);
    if (s.can_shuffle || spotify) && x + 24.0 <= r.x + r.w {
        x += action_chip(p, x, mid + 19.0, '\u{E8B1}', s.shuffle, accent, MusicAction::ToggleShuffle, hits) + 5.0;
    }
    if (s.can_repeat || spotify) && x + 24.0 <= r.x + r.w {
        let glyph = if s.repeat == RepeatMode::One { '\u{E8ED}' } else { '\u{E8EE}' };
        x += action_chip(p, x, mid + 19.0, glyph, s.repeat != RepeatMode::Off, accent, MusicAction::CycleRepeat, hits) + 5.0;
    }
    if spotify && x + 24.0 <= r.x + r.w {
        action_chip(p, x, mid + 19.0, '\u{E721}', search_open, accent, MusicAction::ToggleSearch, hits);
    }
}

/// The seek line: a wave for the played part (flat while paused), a pill
/// thumb, and a plain track for the rest. `r.y` is the line's centre.
fn draw_seek(p: &mut Painter, r: RectF, frac: f32, phase: Option<f32>, accent: Rgba) {
    let theme = p.theme.clone();
    let (x0, x1, y) = (r.x + 1.5, r.x + r.w - 1.5, r.y);
    let thumb = x0 + (x1 - x0) * frac.clamp(0.0, 1.0);
    if thumb - 6.0 > x0 {
        let (amp, ph) = phase.map_or((0.0, 0.0), |ph| (WAVE_AMP, ph));
        let pts = crate::ui::curves::wave_points(x0, thumb - 6.0, y, amp, WAVE_LEN, ph, 10.0);
        // Paused, the played part rests a little dimmer.
        let c = if phase.is_some() { accent } else { Rgba(accent.0, accent.1, accent.2, 0xA0) };
        p.stroke(&pts, 3.0, c);
    }
    if thumb + 6.0 < x1 {
        p.stroke(&[Vector2 { x: thumb + 6.0, y }, Vector2 { x: x1, y }], 3.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x2E));
    }
    p.round_rect(RectF { x: thumb - 2.0, y: y - 8.0, w: 4.0, h: 16.0 }, 2.0, theme.text);
}

/// What is left, counted in whole seconds: it changes together with the time
/// that has passed, not a moment later.
pub(super) fn left_ms(duration: u64, shown: u64) -> u64 {
    (duration / 1000).saturating_sub(shown / 1000) * 1000
}

pub fn fmt_time(ms: u64) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A short name for the app behind a media session (its AppUserModelID).
pub fn app_name(app_id: &str) -> String {
    let lower = app_id.to_ascii_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("opera", "Opera"),
        ("brave", "Brave"),
        ("vivaldi", "Vivaldi"),
        ("308046b0af4a39cb", "Firefox"),
        ("firefox", "Firefox"),
        ("zunemusic", "Media Player"),
        ("applemusic", "Apple Music"),
        ("youtube", "YouTube"),
    ];
    if let Some((_, name)) = known.iter().find(|(k, _)| lower.contains(k)) {
        return (*name).to_string();
    }
    let last = app_id.rsplit(['!', '\\', '/']).next().unwrap_or(app_id);
    let stem = last.strip_suffix(".exe").or_else(|| last.strip_suffix(".EXE")).unwrap_or(last);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c.flat_map(|ch| ch.to_lowercase())).collect(),
        None => String::new(),
    }
}

impl MusicPanel {
    /// Album art (or a placeholder): glowing in the accent while playing,
    /// darker while paused, with a badge of bars on its corner that move
    /// with the music (`phase`).
    fn draw_art(&self, p: &mut Painter, art: RectF, accent: Rgba, phase: Option<f32>) {
        let theme = p.theme.clone();
        if phase.is_some() {
            p.glow(art.x + art.w / 2.0, art.y + art.h / 2.0, art.w * 0.9, Rgba(accent.0, accent.1, accent.2, GLOW_ALPHA));
        }
        match &self.art {
            Some(bmp) => p.image(bmp, art, ART_RADIUS),
            _ => {
                p.round_rect(art, ART_RADIUS, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
                p.icon(GLYPH_MUSIC, art, 28.0, theme.subtext);
            }
        }
        if phase.is_none() {
            p.round_rect(art, ART_RADIUS, Rgba(0, 0, 0, PAUSED_SHADE));
        }
        let ring = RectF { x: art.x + art.w - 22.0, y: art.y + art.h - 22.0, w: 30.0, h: 30.0 };
        p.round_rect(ring, 10.0, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, 0xFF));
        let badge = ring.inset(3.0);
        p.round_rect(badge, 8.0, accent);
        let ink = ink_on(accent);
        let (bar_w, gap, tall) = (2.6, 2.4, badge.h * 0.56);
        let x0 = badge.x + (badge.w - 3.0 * bar_w - 2.0 * gap) / 2.0;
        let bottom = badge.y + (badge.h + tall) / 2.0;
        for (i, h) in eq_bars(phase).into_iter().enumerate() {
            let x = x0 + i as f32 * (bar_w + gap);
            p.round_rect(RectF { x, y: bottom - tall * h, w: bar_w, h: tall * h }, bar_w / 2.0, ink);
        }
    }

    pub(super) fn draw_playing(&mut self, p: &mut Painter, area: RectF, s: &MediaSnapshot, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let accent = self.accent(theme.accent);
        let now = super::now_ms();
        let key = s.track_key();
        let last = self.shown_pos.as_ref().filter(|(k, _)| *k == key).map(|(_, p)| *p);
        let pos = steady_position(last, estimate_position(s, now), s.playing);
        let lyric = self.lyric_pair(s, pos);
        let note = lyric_note(self.lyrics_on, self.lines_for(&key));
        self.shown_pos = Some((key, pos));
        let mut content = area;
        if self.search.active() && is_spotify(&s.app_id) {
            let bar = RectF { x: area.x, y: area.y, w: area.w, h: 28.0 };
            draw_spotify_search(p, bar, &self.search, accent, hits);
            content.y += 34.0;
            content.h = (content.h - 34.0).max(0.0);
        }
        let block = ART + SEEK_GAP + 26.0 + if lyric.is_some() || note.is_some() { LYRIC_H } else { 0.0 };
        let top = (content.y + (content.h - block) / 2.0).max(content.y).round();
        let (art, text, ctl) = row_boxes(content, top);
        let phase = s.playing.then(|| wave_phase(now));
        self.draw_art(p, art, accent, phase);
        draw_titles(p, text, s, accent, s.playing, self.search.active(), hits);
        let glow = self.pressed.and_then(|(a, at)| press_glow(now.saturating_sub(at)).map(|k| (a, k)));
        draw_controls(p, ctl, s.playing, accent, glow, hits);
        self.draw_volume(p, ctl, accent, hits);

        let duration = s.duration_ms;
        let frac = match (self.drag, duration) {
            (Some(f), _) => f,
            (None, 0) => 0.0,
            (None, d) => pos as f32 / d as f32,
        };
        let seek_y = art.y + ART + SEEK_GAP;
        draw_seek(p, RectF { x: area.x, y: seek_y, w: area.w, h: 0.0 }, frac, phase, accent);
        if duration > 0 {
            hits.push(HitRegion {
                rect: RectF { x: area.x, y: seek_y - 12.0, w: area.w, h: 24.0 },
                action: Action::Music(MusicAction::Seek(0.0)),
                drag: true,
            });
        }
        let times = RectF { x: area.x, y: seek_y + 9.0, w: area.w, h: 18.0 };
        let mono = TextStyle { size: 12.5, weight: 600, color: theme.subtext, mono: true, ..TextStyle::default() };
        if duration > 0 {
            let shown_ms = (frac.clamp(0.0, 1.0) as f64 * duration as f64) as u64;
            p.text(&fmt_time(shown_ms), times, &mono);
            let rem = format!("-{}", fmt_time(left_ms(duration, shown_ms)));
            p.text(&rem, times, &TextStyle { align: Align::Right, ..mono });
        } else {
            let left = if pos > 0 { fmt_time(pos) } else { "--:--".into() };
            p.text(&left, times, &mono);
            p.text("--:--", times, &TextStyle { align: Align::Right, ..mono });
            let hint = TextStyle { size: 11.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Player doesn't report progress"), times, &hint);
        }

        draw_lyrics(p, area, times.y, lyric, note);
    }
}
