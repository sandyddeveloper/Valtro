//! The Widgets tab: three tiles side by side.

use super::ambient_card::{AmbientAction, draw_ambient_card};
use super::drives::{self, Drive};
use super::drives_card::DrivesCard;
use super::focus::FocusState;
use super::timer::{self, State, Timer, left_text, now_ms};
use super::timer_card::{TIMER_MIN_W, TimerCard};
use super::weather_card::WeatherCard;
use crate::calendar::dates::Day;
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{CountdownView, Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::sound::{self, AlertSource};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(crate) const GAP: f32 = 8.0;
/// The tab's width, as asked in #55: half for the weather, about a third for
/// the drives, and the rest for the timer's compact list.
const WEATHER_SHARE: f32 = 0.50;
const DRIVES_SHARE: f32 = 0.31;
const PAD: f32 = 14.0;
const RADIUS: f32 = 16.0;
const TILE_ALPHA: u8 = 0x12;
pub(crate) const BUTTON_ALPHA: u8 = 0x1C;
const TICK_MS: u32 = 1000;

/// User actions emitted by interactive controls in the Widgets tab.
#[derive(Clone, Debug, PartialEq)]
pub enum WidgetAction {
    /// Type (another) place for the weather.
    EditPlace,
    UseCurrentLocation,
    SwitchUnit,
    Start(u32),
    StartFocus(u32, u32),
    ToggleShield,
    ToggleAmbient,
    PauseOrGoOn,
    Stop,
    /// Show this drive in File Explorer.
    OpenDrive(char),
}

/// Widgets tab controller hosting weather, fixed drives, and countdown timer tiles.
#[derive(Default)]
pub struct WidgetsPanel {
    pub(super) weather: WeatherCard,
    pub(super) drives: Vec<Drive>,
    pub(super) timer: Timer,
    pub(super) focus: FocusState,
    pub(super) show_ambient: bool,
    pub(super) ambient: crate::sound::ambient::AmbientState,
    popups: Vec<PopupKind>,
}

pub(crate) fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub(crate) fn text_style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

pub(super) fn centered_style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { align: Align::Center, ..text_style(size, weight, color) }
}

pub(crate) fn draw_tile_surface(p: &mut Painter, r: RectF) -> RectF {
    let tint = faint(p.theme.text, TILE_ALPHA);
    p.round_rect(r, RADIUS, tint);
    r.inset(PAD)
}

/// The weather, drives and timer side by side across `area` (#55).
pub(super) fn columns(area: RectF) -> (RectF, RectF, RectF) {
    let room = area.w - 2.0 * GAP;
    let timer_w = (room * (1.0 - WEATHER_SHARE - DRIVES_SHARE)).max(TIMER_MIN_W);
    let drives_w = room * DRIVES_SHARE;
    let weather = RectF { w: room - drives_w - timer_w, ..area };
    let drives = RectF { x: weather.x + weather.w + GAP, w: drives_w, ..area };
    let timer = RectF { x: drives.x + drives_w + GAP, w: timer_w, ..area };
    (weather, drives, timer)
}

impl WidgetsPanel {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Panel for WidgetsPanel {
    fn id(&self) -> PanelId {
        PanelId::Widgets
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.weather.follow(&ctx.cfg.widgets);
        self.weather.ask(ctx.tx);
        self.drives = drives::read();
        self.ambient = crate::sound::ambient::load();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.weather.stop_editing();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let (weather, middle, timer) = columns(area);
        self.weather.draw(p, weather, hits);
        if self.show_ambient {
            let mut amb_hits = Vec::new();
            draw_ambient_card(p, middle, &self.ambient, &mut amb_hits);
            for (r, act) in amb_hits {
                let drag = matches!(act, AmbientAction::SetLayer(..));
                hits.push(HitRegion { rect: r, action: Action::Ambient(act), drag });
            }
        } else {
            DrivesCard::draw(p, middle, &self.drives, hits);
        }
        TimerCard::draw(p, timer, self.timer, self.focus, self.show_ambient, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        if let Action::Ambient(act) = a {
            self.ambient = match act {
                AmbientAction::TogglePlay => crate::sound::ambient::toggle_play(),
                AmbientAction::ToggleFocusSync => crate::sound::ambient::toggle_focus_sync(),
                AmbientAction::ToggleWeatherSync => crate::sound::ambient::toggle_weather_sync(),
                AmbientAction::SetLayer(idx, vol) => crate::sound::ambient::set_layer(*idx, *vol),
            };
            if matches!(act, AmbientAction::ToggleWeatherSync) && let Some(r) = &self.weather.report {
                crate::sound::ambient::sync_weather_sky(&format!("{:?}", r.sky));
                self.ambient = crate::sound::ambient::snapshot();
            }
            if matches!(act, AmbientAction::ToggleFocusSync) {
                crate::sound::ambient::sync_focus_active(self.focus.is_active() && !self.focus.is_paused());
                self.ambient = crate::sound::ambient::snapshot();
            }
            return true;
        }
        let Action::Widget(a) = a else { return false };
        match a {
            WidgetAction::EditPlace => self.weather.edit(ctx.hwnd),
            WidgetAction::UseCurrentLocation => self.weather.use_current_location(ctx.tx),
            WidgetAction::SwitchUnit => self.weather.switch_unit(),
            WidgetAction::Start(m) => {
                sound::stop_alarm(AlertSource::Timer);
                self.focus = self.focus.stop();
                sound::ambient::sync_focus_active(false);
                self.timer = self.timer.start(*m, now_ms());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::StartFocus(work, brk) => {
                sound::stop_alarm(AlertSource::Timer);
                self.focus = self.focus.start(*work, *brk);
                sound::ambient::sync_focus_active(true);
                self.timer = self.timer.start(*work, now_ms());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::ToggleShield => self.focus = self.focus.toggle_shield(),
            WidgetAction::ToggleAmbient => self.show_ambient = !self.show_ambient,
            WidgetAction::PauseOrGoOn => {
                self.timer = self.timer.pause_or_go_on(now_ms());
                self.focus = self.focus.toggle_pause();
                sound::ambient::sync_focus_active(self.focus.is_active() && !self.focus.is_paused());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::Stop => {
                sound::stop_alarm(AlertSource::Timer);
                self.timer = self.timer.stop();
                self.focus = self.focus.stop();
                sound::ambient::sync_focus_active(false);
            }
            WidgetAction::OpenDrive(letter) => {
                crate::controls::system::open(&drives::root(*letter));
                ctx.tx.send(AppEvent::CloseIsland);
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Weather { place, answer } => self.weather.on_weather(place, answer),
            AppEvent::ConfigChanged => {
                self.weather.follow(&ctx.cfg.widgets);
                self.weather.ask(ctx.tx);
                false
            }
            AppEvent::TimerEnded(run) => {
                let Some(t) = self.timer.ended(*run) else { return false };
                if self.focus.is_active() {
                    let (next_focus, worked_ms, next_break) = self.focus.advance_on_end();
                    self.focus = next_focus;
                    if let Some(ms) = worked_ms {
                        ctx.tx.send(AppEvent::FocusLogged { day: Day::today().number(), ms });
                    }
                    if let Some(brk) = next_break {
                        self.timer = t.start(brk, now_ms());
                        timer::wait(self.timer, ctx.tx.clone());
                        sound::play_once(&ctx.cfg.sounds.timer_tone, &ctx.cfg.sounds.timer_custom, ctx.cfg.sounds.volume);
                        self.popups.push(PopupKind::Note { glyph: '\u{E916}', title: tr("Focus complete").into(), detail: trf("Break started ({} min)", &[&brk]) });
                        return true;
                    }
                }
                self.timer = t;
                sound::ambient::sync_focus_active(false);
                sound::start_alarm(AlertSource::Timer, &ctx.cfg.sounds);
                self.popups.push(PopupKind::Timer { minutes: t.minutes });
                true
            }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(TICK_MS)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        self.weather.on_char(c, ctx.tx)
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn countdown(&self) -> Option<String> {
        if self.timer.state == State::Done {
            return Some(tr("Time's up").into());
        }
        let show = self.timer.is_running() || (self.focus.is_active() && self.timer.left(now_ms()).is_some());
        show.then(|| left_text(self.timer.left(now_ms()).unwrap_or(0)))
    }

    fn countdown_view(&self) -> Option<CountdownView> {
        if self.timer.state == State::Done {
            return Some(CountdownView { label: tr("Time's up").into(), fraction: 1.0, focus: false, is_break: false, paused: false, shielded: false, done: true });
        }
        let now = now_ms();
        let left = self.timer.left(now)?;
        if !self.timer.is_running() && !self.focus.is_active() {
            return None;
        }
        Some(CountdownView {
            label: left_text(left),
            fraction: self.timer.fraction(now),
            focus: self.focus.is_active(),
            is_break: self.focus.is_break(),
            paused: self.focus.is_paused(),
            shielded: self.focus.is_shielded(),
            done: false,
        })
    }

    fn blocks_distractions(&self) -> bool {
        self.focus.is_shielded()
    }
}
