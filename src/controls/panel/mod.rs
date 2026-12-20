//! The Quick Controls tab, laid out like Windows' quick settings: volume
//! (with the output device) and brightness on the left, two pages of
//! tiles on the right, battery and a settings button underneath. The work
//! runs on a service thread that exists only while the tab is open.

mod actions;
mod cards;
mod detail;
mod detail_rows;
mod model;
mod tiles;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ui;

use super::privacy::{self, PrivacySnapshot};
use super::service::{ControlAction, ControlsState, DetailKind, Service};
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use cards::{FOOT_H, GAP, OUTPUT_GAP, OUTPUT_ROW_H, WHEEL_STEP, left_cards};
use detail::{detail_help, detail_link};
use model::{detail_kind_of, flip, pages};

pub use cards::{battery_color, battery_glyph, volume_glyph};
#[cfg(test)]
pub use detail_rows::{RowControl, detail_rows};
pub use model::{CtlAction, Slider, TileId, merged, should_send, tiles};
#[cfg(test)]
pub use model::{TILES_PER_PAGE, TileKind, TileState};

pub struct ControlsPanel {
    pub(super) service: Option<Service>,
    pub(super) state: Option<ControlsState>,
    dragging: Option<(Slider, f32)>,
    pub(super) last_send: Option<u64>,
    pub(super) outputs_open: bool,
    pub(super) outputs_scroll: f32,
    pub(super) apps_open: bool,
    pub(super) apps_scroll: f32,
    pub(super) over_left: bool,
    left_end_x: f32,
    page: usize,
    /// Where the pages are scrolled to while the wheel glides between them
    /// (DIP); none when the page is simply the one chosen.
    page_scroll: Option<f32>,
    detail: Option<DetailKind>,
    pub(super) detail_scroll: f32,
    /// A network or device being connected (cleared by the next state).
    pub(super) pending: Option<String>,
    pub(super) privacy: PrivacySnapshot,
}

impl ControlsPanel {
    pub fn new() -> Self {
        ControlsPanel {
            service: None,
            state: None,
            dragging: None,
            last_send: None,
            outputs_open: false,
            outputs_scroll: 0.0,
            apps_open: false,
            apps_scroll: 0.0,
            over_left: false,
            left_end_x: 0.0,
            page: 0,
            page_scroll: None,
            detail: None,
            detail_scroll: 0.0,
            pending: None,
            privacy: PrivacySnapshot::default(),
        }
    }
}

impl Panel for ControlsPanel {
    fn id(&self) -> PanelId {
        PanelId::Controls
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.service.is_none() {
            self.service = Some(Service::start(ctx.tx.clone()));
        }
        let muted = self.state.as_ref().and_then(|s| s.mic_muted).unwrap_or(false);
        self.privacy = privacy::poll(muted);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.service = None;
        self.dragging = None;
        self.last_send = None;
        self.outputs_open = false;
        self.outputs_scroll = 0.0;
        self.apps_open = false;
        self.apps_scroll = 0.0;
        self.detail = None;
        self.pending = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let Some(st) = self.state.clone() else {
            let t = TextStyle { size: 12.5, color: p.theme.subtext, align: Align::Center, ..TextStyle::default() };
            return p.text(tr("Loading controls…"), area, &t);
        };
        if let Some(kind) = self.detail {
            return self.draw_detail(p, area, kind, &st, hits);
        }
        let left_w = (area.w * 0.42).floor();
        self.left_end_x = area.x + left_w + GAP / 2.0;
        let left = RectF { w: left_w, h: area.h - FOOT_H - GAP, ..area };
        let right = RectF { x: area.x + left_w + GAP + 4.0, w: area.w - left_w - GAP - 4.0, ..area };
        if self.apps_open {
            self.draw_apps(p, left, &st, hits);
        } else if self.outputs_open {
            self.draw_outputs(p, left, &st, hits);
        } else {
            let (volume, brightness) = left_cards(left);
            self.draw_volume(p, volume, &st, hits);
            self.draw_brightness(p, brightness, &st, hits);
        }
        self.draw_footer(p, RectF { y: area.y + area.h - FOOT_H, h: FOOT_H, ..RectF { w: left_w, ..area } }, &st, hits);
        self.draw_tiles(p, right, &st, hits);
    }

    fn on_action(&mut self, a: &Action, _ctx: &mut Ctx) -> bool {
        let Action::Ctl(a) = a else { return false };
        match a {
            CtlAction::Slider(_) => false,
            CtlAction::Slide(s, f, done) => self.slide(*s, *f, *done),
            CtlAction::ShowOutputs => {
                self.outputs_open = !self.outputs_open;
                if self.outputs_open {
                    let idx = self.state.as_ref().and_then(|s| s.outputs.iter().position(|o| o.default)).unwrap_or(0);
                    let step = OUTPUT_ROW_H + OUTPUT_GAP;
                    self.outputs_scroll = if idx >= 5 { (idx.saturating_sub(3)) as f32 * step } else { 0.0 };
                }
                true
            }
            CtlAction::ShowApps => {
                self.apps_open = !self.apps_open;
                self.apps_scroll = 0.0;
                self.outputs_open = false;
                if self.apps_open { self.act(ControlAction::Rescan); }
                true
            }
            CtlAction::AppMute(i) => self.toggle_app_mute(*i),
            CtlAction::PickOutput(i) => self.pick_output(*i),
            CtlAction::SwitchScreen => {
                self.act(ControlAction::SwitchScreen);
                false
            }
            CtlAction::SpeakerMute => {
                let Some(st) = &mut self.state else { return false };
                let Some(v) = st.volume.as_mut() else { return false };
                v.1 = !v.1;
                let a = ControlAction::SpeakerMute(v.1);
                self.act(a);
                true
            }
            CtlAction::Toggle(id) => {
                let Some(st) = &mut self.state else { return false };
                let Some(a) = flip(st, *id) else { return false };
                self.act(a);
                true
            }
            CtlAction::More(id) => match detail_kind_of(*id) {
                Some(kind) => self.open_detail(kind),
                None => false,
            },
            CtlAction::Back => self.close_detail(),
            CtlAction::Rescan => {
                self.act(ControlAction::Rescan);
                false
            }
            CtlAction::MoreSettings => {
                if let Some(kind) = self.detail {
                    self.act(ControlAction::Open(detail_link(kind).1));
                }
                false
            }
            CtlAction::Help => {
                let help = self.detail.zip(self.state.as_ref()).and_then(|(kind, st)| detail_help(kind, st));
                if let Some((_, page)) = help {
                    self.act(ControlAction::Open(page));
                }
                false
            }
            CtlAction::WifiRow(_) | CtlAction::BtRow(_) | CtlAction::AccessRow(_) | CtlAction::ProjectRow(_) | CtlAction::CastRow => {
                self.row_action(a)
            }
            CtlAction::Page(i) => {
                self.page = *i;
                self.page_scroll = None;
                true
            }
            CtlAction::Settings => {
                self.act(ControlAction::Open("ms-settings:"));
                false
            }
        }
    }

    fn on_hover(&mut self, x: f32, _y: f32) {
        self.over_left = x <= self.left_end_x;
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, offset: f32) {
        if self.detail.is_some() {
            self.detail_scroll = offset;
        } else if self.apps_open && self.over_left {
            self.apps_scroll = offset;
        } else if self.outputs_open && self.over_left {
            self.outputs_scroll = offset;
        } else {
            self.page_scroll = Some(offset);
        }
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let step = delta as f32 / 120.0 * WHEEL_STEP;
        if self.detail.is_some() {
            self.detail_scroll = (self.detail_scroll - step).max(0.0);
            return true;
        }
        if self.outputs_open && self.over_left {
            self.outputs_scroll = (self.outputs_scroll - step).max(0.0);
            return true;
        }
        if self.apps_open && self.over_left {
            self.apps_scroll = (self.apps_scroll - step).max(0.0);
            return true;
        }
        let n = self.state.as_ref().map_or(1, |st| pages(tiles(st).len()));
        let page = if delta < 0 { (self.page + 1).min(n - 1) } else { self.page.saturating_sub(1) };
        let changed = page != self.page;
        self.page = page;
        self.page_scroll = None;
        changed
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Controls(s) => {
                if self.service.as_ref().is_some_and(|v| v.is_old(s)) {
                    return false;
                }
                self.pending = None;
                self.state = Some(merged(s.clone(), self.dragging));
                true
            }
            AppEvent::Volume { level, muted, .. } => {
                let Some(st) = &mut self.state else { return false };
                if !matches!(self.dragging, Some((Slider::Volume, _))) {
                    st.volume = Some((*level, *muted));
                }
                true
            }
            AppEvent::MicMuted(m) => {
                self.privacy.mic_muted = *m;
                let Some(st) = &mut self.state else { return true };
                st.mic_muted = Some(*m);
                true
            }
            AppEvent::Privacy(snap) => {
                self.privacy = snap.clone();
                true
            }
            AppEvent::Brightness(b) => {
                let Some(st) = &mut self.state else { return false };
                if !matches!(self.dragging, Some((Slider::Brightness, _))) {
                    st.brightness = Some(f32::from(*b) / 100.0);
                }
                true
            }
            _ => false,
        }
    }
}
