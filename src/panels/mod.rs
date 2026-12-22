//! Polymorphic `Panel` trait and `PanelId` metadata for all expanded island tabs.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use crate::config::{Config, Rgba};
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

/// Identifiers for all 15 Dynamic Island tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PanelId {
    Music,
    Ai,
    Phone,
    Calendar,
    Todo,
    Notes,
    Widgets,
    Vitals,
    Network,
    Markets,
    Dev,
    BtGrid,
    EyeCare,
    Wallpapers,
    Search,
    Tools,
    Shelf,
    TaskMgr,
    ScreenTime,
    Clipboard,
    Notifications,
    Controls,
}

impl PanelId {
    pub fn config_name(self) -> &'static str {
        match self {
            PanelId::Music => "music",
            PanelId::Ai => "ai",
            PanelId::Phone => "phone",
            PanelId::Calendar => "calendar",
            PanelId::Todo => "todo",
            PanelId::Notes => "notes",
            PanelId::Widgets => "widgets",
            PanelId::Vitals => "vitals",
            PanelId::Network => "network",
            PanelId::Markets => "markets",
            PanelId::Dev => "dev",
            PanelId::BtGrid => "bluetooth",
            PanelId::EyeCare => "eyecare",
            PanelId::Wallpapers => "wallpapers",
            PanelId::Search => "search",
            PanelId::Tools => "tools",
            PanelId::Shelf => "shelf",
            PanelId::TaskMgr => "taskmgr",
            PanelId::ScreenTime => "screentime",
            PanelId::Clipboard => "clipboard",
            PanelId::Notifications => "notifications",
            PanelId::Controls => "controls",
        }
    }

    pub fn from_config_name(s: &str) -> Option<PanelId> {
        match s.to_ascii_lowercase().as_str() {
            "music" => Some(PanelId::Music),
            "ai" => Some(PanelId::Ai),
            "phone" => Some(PanelId::Phone),
            "calendar" => Some(PanelId::Calendar),
            "todo" => Some(PanelId::Todo),
            "notes" => Some(PanelId::Notes),
            "widgets" => Some(PanelId::Widgets),
            "vitals" => Some(PanelId::Vitals),
            "network" => Some(PanelId::Network),
            "markets" => Some(PanelId::Markets),
            "dev" => Some(PanelId::Dev),
            "bluetooth" => Some(PanelId::BtGrid),
            "eyecare" => Some(PanelId::EyeCare),
            "wallpapers" => Some(PanelId::Wallpapers),
            "search" => Some(PanelId::Search),
            "tools" => Some(PanelId::Tools),
            "shelf" => Some(PanelId::Shelf),
            "taskmgr" => Some(PanelId::TaskMgr),
            "screentime" => Some(PanelId::ScreenTime),
            "clipboard" => Some(PanelId::Clipboard),
            "notifications" => Some(PanelId::Notifications),
            "controls" => Some(PanelId::Controls),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            PanelId::Music => k!("Music"),
            PanelId::Ai => k!("AI"),
            PanelId::Phone => k!("Phone"),
            PanelId::Calendar => k!("Calendar"),
            PanelId::Todo => k!("Todo"),
            PanelId::Notes => k!("Notes"),
            PanelId::Widgets => k!("Widgets"),
            PanelId::Vitals => k!("System Vitals"),
            PanelId::Network => k!("Network & IP"),
            PanelId::Markets => k!("Markets & Sports"),
            PanelId::Dev => k!("Dev Hub"),
            PanelId::BtGrid => k!("Bluetooth Grid"),
            PanelId::EyeCare => k!("Eye Care"),
            PanelId::Wallpapers => k!("Wallpapers"),
            PanelId::Search => k!("Search"),
            PanelId::Tools => k!("Tools"),
            PanelId::Shelf => k!("File shelf"),
            PanelId::TaskMgr => k!("Task Manager"),
            PanelId::ScreenTime => k!("Screen time"),
            PanelId::Clipboard => k!("Clipboard"),
            PanelId::Notifications => k!("Notifications"),
            PanelId::Controls => k!("Quick Controls"),
        }
    }

    pub fn glyph(self) -> char {
        match self {
            PanelId::Music => '\u{E8D6}',
            PanelId::Ai => '\u{E99A}',
            PanelId::Phone => '\u{E8EA}',
            PanelId::Calendar => '\u{E787}',
            PanelId::Todo => '\u{E73A}',
            PanelId::Notes => '\u{E70B}',
            PanelId::Widgets => '\u{ECA5}',
            PanelId::Vitals => '\u{EC4A}',
            PanelId::Network => '\u{EC27}',
            PanelId::Markets => '\u{E9D2}',
            PanelId::Dev => '\u{E943}',
            PanelId::BtGrid => '\u{E702}',
            PanelId::EyeCare => '\u{E7B3}',
            PanelId::Wallpapers => '\u{E91B}',
            PanelId::Search => '\u{E721}',
            PanelId::Tools => '\u{E90F}',
            PanelId::Shelf => '\u{E7B8}',
            PanelId::TaskMgr => '\u{E9D9}',
            PanelId::ScreenTime => '\u{E823}',
            PanelId::Clipboard => '\u{E77F}',
            PanelId::Notifications => '\u{EA8F}',
            PanelId::Controls => '\u{E713}',
        }
    }
}

pub fn panel_order(names: &[String]) -> Vec<PanelId> {
    let mut out = Vec::new();
    for id in names.iter().filter_map(|n| PanelId::from_config_name(n)) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn reordered(names: &[String], shown: &[PanelId]) -> Vec<String> {
    let mut next = shown.iter().map(|id| id.config_name().to_string());
    let mut out = Vec::new();
    for name in names {
        match PanelId::from_config_name(name) {
            Some(id) if shown.contains(&id) => out.extend(next.next()),
            _ => out.push(name.clone()),
        }
    }
    out.extend(next);
    out
}

/// Shared runtime services passed into panel callbacks.
pub struct Ctx<'a> {
    pub cfg: &'a Config,
    pub tx: &'a EventSender,
    pub hwnd: HWND,
    pub dev: &'a RenderDevice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StripIndicator {
    pub glyph: char,
    pub color: Rgba,
    pub badge: Option<String>,
}

/// Rich countdown snapshot rendered as a live progress ring on the collapsed pill.
#[derive(Clone, Debug, PartialEq)]
pub struct CountdownView {
    pub label: String,
    pub fraction: f32,
    pub focus: bool,
    pub is_break: bool,
    pub paused: bool,
    pub shielded: bool,
    pub done: bool,
}

/// Compact closed-pill HUD readout for live FPS, temperature, and active Cooldown state.
#[derive(Clone, Debug, PartialEq)]
pub struct VitalsHud {
    pub fps: u32,
    pub temp_c: Option<f32>,
    pub cooling: bool,
    pub target_c: u32,
    pub fan_rpm: Option<u32>,
}

/// Live summary shown on each Radial Wheel sector when Sidebar opens.
#[derive(Clone, Debug, PartialEq)]
pub struct WheelSummary {
    pub value: String,
    pub detail: String,
    pub accent: Rgba,
}

/// Live activity snapshot rendered on the collapsed island.
pub struct Live {
    pub art: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
    pub color: Rgba,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub lyric: Option<String>,
    pub next_lyric_ms: Option<u32>,
}

/// OOP interface implemented by every tab in the expanded Dynamic Island.
pub trait Panel {
    fn id(&self) -> PanelId;
    fn on_open(&mut self, ctx: &mut Ctx);
    fn on_close(&mut self, ctx: &mut Ctx);
    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>);
    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool;
    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool;
    fn strip_indicator(&self) -> Option<StripIndicator> { None }
    fn tick_ms(&self) -> Option<u32> { None }
    fn on_char(&mut self, _c: char, _ctx: &mut Ctx) -> bool { false }
    fn on_key(&mut self, _key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool { false }
    fn on_press(&mut self, _x: f32, _y: f32, _ctx: &mut Ctx) -> bool { false }
    fn on_press_move(&mut self, _x: f32, _y: f32) {}
    fn on_press_end(&mut self, _let_go: bool, _ctx: &mut Ctx) -> bool { false }
    fn on_hover(&mut self, _x: f32, _y: f32) {}
    fn holds_open(&self) -> bool { false }
    fn smooth_wheel(&self) -> bool { false }
    fn set_scroll(&mut self, _offset: f32) {}
    fn glide_request(&mut self) -> Option<crate::ui::glide::Request> { None }
    fn on_wheel(&mut self, _delta: i32) -> bool { false }
    fn on_visibility(&mut self, _visible: bool) {}
    fn take_popups(&mut self) -> Vec<crate::popups::PopupKind> { Vec::new() }
    fn countdown(&self) -> Option<String> { None }
    fn countdown_view(&self) -> Option<CountdownView> { None }
    fn pinned_note(&self) -> Option<(String, bool)> { None }
    fn vitals_hud(&self) -> Option<VitalsHud> { None }
    fn wheel_summary(&self) -> Option<WheelSummary> { None }
    fn blocks_distractions(&self) -> bool { false }
    fn live(&self) -> Option<Live> { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_order_keeps_config_order_drops_unknown_and_dupes() {
        let names = ["clipboard", "bogus", "music", "clipboard"].map(String::from);
        assert_eq!(panel_order(&names), [PanelId::Clipboard, PanelId::Music]);
    }

    #[test]
    fn reordering_leaves_tabs_not_shown_in_place() {
        let names = ["music", "controls", "notes"].map(String::from);
        assert_eq!(reordered(&names, &[PanelId::Notes, PanelId::Music]), ["notes", "controls", "music"]);
    }

    #[test]
    fn config_names_round_trip() {
        let names = crate::config::Config::default().panels;
        let order = panel_order(&names);
        assert_eq!(order.len(), names.len());
        assert_eq!(order.iter().map(|id| id.config_name()).collect::<Vec<_>>(), names);
        assert_eq!(PanelId::from_config_name("MUSIC"), Some(PanelId::Music));
    }
}
