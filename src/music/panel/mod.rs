//! The music panel: art, title, artist, seek bar and transport buttons, plus
//! the closed island's live activity (art + equaliser) while playing.

mod controls;
mod draw;
mod lyrics_view;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_render;

pub use draw::app_name;
#[cfg(test)]
pub use draw::fmt_time;
#[cfg(test)]
pub use lyrics_view::live_lyric;
#[cfg(test)]
pub(super) use state::local_update;
pub(super) use state::now_ms;

use std::collections::VecDeque;
use std::sync::Arc;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};

use super::lyrics::LyricLine;
use super::session::MusicService;
use super::{MediaSnapshot, MusicAction, empty};
use crate::config::Rgba;
use crate::controls::audio::Audio;
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::panels::{Ctx, Live, Panel, PanelId};
use crate::ui::brand::Brands;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

pub(super) const ART: f32 = 88.0;
/// Decoded art size (px); big enough for the panel at 200 % scaling.
pub(super) const ART_DECODE_PX: u32 = 192;
/// Redraw interval while the wave moves or a button press fades (~30 fps).
pub(super) const FRAME_MS: u32 = 33;
/// How long a pressed button's glow takes to fade.
pub(super) const PRESS_MS: u64 = 260;
/// Time for the seek wave to travel one wavelength.
pub(super) const WAVE_PERIOD_MS: u64 = 1400;
pub(super) const BUTTON_R: f32 = 22.0;
pub(super) const PREV_FROM_RIGHT: f32 = 128.0;
/// Clear space between the titles and the first button.
pub(super) const TEXT_GAP: f32 = 16.0;

pub(super) type TrackKey = (String, String);

/// Active media playback tab and collapsed-island live status provider.
pub struct MusicPanel {
    svc: MusicService,
    pub(super) snap: Option<MediaSnapshot>,
    pub(super) art_src: Option<Arc<Vec<u8>>>,
    pub(super) art: Option<ID2D1Bitmap1>,
    pub(super) art_accent: Option<Rgba>,
    /// Seek fraction while the user drags the bar.
    pub(super) drag: Option<f32>,
    pub(super) lyrics_on: bool,
    pub(super) closed_lyrics_on: bool,
    /// Recent tracks' lyrics (empty = looked up, none found).
    pub(super) lyrics: VecDeque<(TrackKey, Vec<LyricLine>)>,
    pub(super) lyrics_pending: Option<TrackKey>,
    /// The last button pressed and when, for its fading glow.
    pub(super) pressed: Option<(MusicAction, u64)>,
    /// The position last shown, for the track it belongs to.
    pub(super) shown_pos: Option<(TrackKey, u64)>,
    /// The volume row's level and mute: the player's own when its audio
    /// session is found (`volume_key` is then its exe path), else the
    /// speakers' master volume.
    pub(super) audio: Option<Audio>,
    pub(super) volume: Option<(f32, bool)>,
    pub(super) volume_key: Option<String>,
    pub(super) volume_bar: Option<RectF>,
    pub(super) over_volume: bool,
    /// For while nothing plays.
    pub(super) last: Option<empty::Last>,
    pub(super) places: Vec<empty::Place>,
    brands: Brands,
    pub(super) search: Field,
}

impl MusicPanel {
    pub fn new(tx: EventSender) -> Self {
        MusicPanel {
            svc: MusicService::start(tx),
            snap: None,
            art_src: None,
            art: None,
            art_accent: None,
            drag: None,
            lyrics_on: false,
            closed_lyrics_on: false,
            lyrics: VecDeque::new(),
            lyrics_pending: None,
            pressed: None,
            shown_pos: None,
            audio: None,
            volume: None,
            volume_key: None,
            volume_bar: None,
            over_volume: false,
            last: None,
            places: Vec::new(),
            brands: Brands::default(),
            search: Field::default(),
        }
    }

    fn launch_spotify_search(&mut self) {
        let q = self.search.text.trim();
        let url = if q.is_empty() {
            "spotify:".to_string()
        } else {
            let enc: String = q.bytes().map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                b' ' => "%20".to_string(),
                _ => format!("%{b:02X}"),
            }).collect();
            format!("spotify:search:{enc}")
        };
        crate::controls::system::open(&url);
        self.search.release();
        self.search.text.clear();
    }
}

impl Panel for MusicPanel {
    fn id(&self) -> PanelId {
        PanelId::Music
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.snap.is_none() {
            self.refresh_places(ctx);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.drag = None;
        self.volume_bar = None;
        self.over_volume = false;
        self.search.let_go();
        self.search.text.clear();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let Some(s) = self.snap.clone() else {
            self.volume_bar = None;
            self.over_volume = false;
            return empty::draw(p, area, self.last.as_ref(), &self.places, &mut self.brands, hits);
        };
        self.draw_playing(p, area, &s, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        match a {
            Action::Listen(i) => {
                if let Some(place) = self.places.get(*i) {
                    crate::controls::system::open(&place.target);
                    ctx.tx.send(AppEvent::CloseIsland);
                }
                false
            }
            Action::Music(MusicAction::ToggleSearch) => {
                if self.search.active() {
                    self.search.release();
                    self.search.text.clear();
                } else {
                    self.search.focus(ctx.hwnd);
                }
                true
            }
            Action::Music(MusicAction::CloseSearch) => {
                self.search.release();
                self.search.text.clear();
                true
            }
            Action::Music(m) => {
                self.drag = None;
                self.svc.act(*m);
                self.apply_local(*m);
                true
            }
            Action::SeekPreview(f) => {
                self.drag = Some(f.clamp(0.0, 1.0));
                true
            }
            Action::SetVolume(f) => {
                self.apply_volume(*f);
                true
            }
            Action::ToggleMute => {
                self.toggle_mute();
                true
            }
            _ => false,
        }
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Media(snap) => {
                self.on_media_snapshot(snap, ctx);
                true
            }
            AppEvent::Volume { level, muted, .. } => {
                // The master volume moved; the row shows the player's own
                // level when it has one, and that did not change.
                if self.volume_key.is_some() {
                    false
                } else {
                    self.volume = Some((*level, *muted));
                    self.snap.is_some()
                }
            }
            AppEvent::ConfigChanged => {
                self.maybe_fetch_lyrics(ctx);
                self.snap.is_some()
            }
            AppEvent::Lyrics { key, lines } => {
                self.store_lyrics(key, lines);
                true
            }
            _ => false,
        }
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_volume = self.volume_bar.is_some_and(|r| r.contains(x, y));
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if !self.over_volume || delta == 0 {
            return false;
        }
        let Some((cur, _)) = self.volume else { return false };
        self.apply_volume(controls::step_volume(cur, delta));
        true
    }

    fn holds_open(&self) -> bool {
        self.search.has_keyboard()
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.search.active() {
            return false;
        }
        self.search.type_char(c);
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        if !self.search.active() {
            return false;
        }
        match key {
            VK_RETURN => self.launch_spotify_search(),
            VK_ESCAPE => {
                self.search.release();
                self.search.text.clear();
            }
            _ => return false,
        }
        true
    }

    fn tick_ms(&self) -> Option<u32> {
        let moving = self.snap.as_ref().is_some_and(|s| s.playing && s.duration_ms > 0);
        let age = self.pressed.map(|(_, at)| now_ms().saturating_sub(at));
        draw::frame_interval(moving, age)
    }

    fn live(&self) -> Option<Live> {
        self.live_snapshot()
    }
}
