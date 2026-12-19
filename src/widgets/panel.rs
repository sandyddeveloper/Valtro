//! The Widgets tab: three tiles side by side.

use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONINFORMATION;

use super::drives::{self, Drive};
use super::drives_card::DrivesCard;
use super::timer::{self, Timer, left_text, now_ms};
use super::timer_card::{TIMER_MIN_W, TimerCard};
use super::weather_card::WeatherCard;
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const GAP: f32 = 8.0;
/// The tab's width, as asked in #55: half for the weather, about a third for
/// the drives, and the rest for the timer's compact list.
const WEATHER_SHARE: f32 = 0.50;
const DRIVES_SHARE: f32 = 0.31;
const PAD: f32 = 14.0;
const RADIUS: f32 = 16.0;
const TILE_ALPHA: u8 = 0x12;
pub(super) const BUTTON_ALPHA: u8 = 0x1C;
const TICK_MS: u32 = 1000;

/// User actions emitted by interactive controls in the Widgets tab.
#[derive(Clone, Debug, PartialEq)]
pub enum WidgetAction {
    /// Type (another) place for the weather.
    EditPlace,
    SwitchUnit,
    Start(u32),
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
    popups: Vec<PopupKind>,
}

pub(super) fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub(super) fn text_style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { size, weight, color, ..TextStyle::default() }
}

pub(super) fn centered_style(size: f32, weight: u16, color: Rgba) -> TextStyle {
    TextStyle { align: Align::Center, ..text_style(size, weight, color) }
}

pub(super) fn draw_tile_surface(p: &mut Painter, r: RectF) -> RectF {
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
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.weather.stop_editing();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let (weather, drives, timer) = columns(area);
        self.weather.draw(p, weather, hits);
        DrivesCard::draw(p, drives, &self.drives, hits);
        TimerCard::draw(p, timer, self.timer, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Widget(a) = a else { return false };
        match a {
            WidgetAction::EditPlace => self.weather.edit(ctx.hwnd),
            WidgetAction::SwitchUnit => self.weather.switch_unit(),
            WidgetAction::Start(m) => {
                self.timer = self.timer.start(*m, now_ms());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::PauseOrGoOn => {
                self.timer = self.timer.pause_or_go_on(now_ms());
                timer::wait(self.timer, ctx.tx.clone());
            }
            WidgetAction::Stop => self.timer = self.timer.stop(),
            WidgetAction::OpenDrive(letter) => {
                crate::controls::system::open(&drives::root(*letter));
                ctx.tx.send(AppEvent::CloseIsland);
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Weather { place, answer } => self.weather.on_weather(place, answer),
            AppEvent::TimerEnded(run) => {
                let Some(t) = self.timer.ended(*run) else { return false };
                self.timer = t;
                self.popups.push(PopupKind::Timer { minutes: t.minutes });
                unsafe {
                    let _ = MessageBeep(MB_ICONINFORMATION);
                }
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
        self.timer.is_running().then(|| left_text(self.timer.left(now_ms()).unwrap_or(0)))
    }
}
