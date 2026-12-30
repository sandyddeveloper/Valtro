//! Cross-platform rendered Dynamic Island UI for macOS (Closed Pill + All Expanded Tabs).

use chrono::{Datelike, Local};
use valtro_core::color::Rgba;
use valtro_core::geometry::{RectF, SizeClass};
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::ambient::MacAmbient;
use crate::clipboard::MacClipboard;
use crate::markets::Quote;
use crate::media::MacTrack;
use crate::notes::{MacNote, load_notes};
use crate::palette::PaletteCmd;
use crate::radios::MacRadios;
use crate::settings::{MacSettings, TodoItem, load_settings, load_todos};
use crate::tasks::MacProc;
use crate::ui_core_tabs::{draw_controls_tab, draw_music_tab, draw_todo_tab, draw_vitals_tab};
use crate::ui_extra_tabs::{draw_markets_tab, draw_notes_tab, draw_radios_tab};
use crate::ui_tabs::{
    draw_calendar_tab, draw_clipboard_tab, draw_search_tab, draw_settings_tab, draw_tasks_tab,
    draw_widgets_tab,
};
use crate::vitals::MacVitals;
use crate::weather::MacWeather;
use crate::widgets::MacWidgets;

pub(crate) const ACCENT: Rgba = Rgba(0xFF, 0x6B, 0x4A, 0xFF);
pub(crate) const TEXT: Rgba = Rgba(0xF5, 0xF5, 0xF7, 0xFF);
pub(crate) const SUBTEXT: Rgba = Rgba(0xA6, 0xA8, 0xB2, 0xFF);
const SURFACE: Rgba = Rgba(0x14, 0x15, 0x19, 0xC2);
pub(crate) const CARD: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x14);
pub(crate) const GREEN: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MacTab {
    Music,
    Search,
    Calendar,
    Todo,
    Notes,
    Widgets,
    Markets,
    Radios,
    Clipboard,
    Tasks,
    Vitals,
    Controls,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MacAction {
    Expand,
    Collapse,
    SelectTab(MacTab),
    PlayPause,
    PrevTrack,
    NextTrack,
    ToggleShuffle,
    ToggleRepeat,
    ToggleSearch,
    OpenSpotify,
    RunPalette(PaletteCmd),
    CalPrev,
    CalNext,
    TimerToggle,
    TimerReset,
    TimerPreset(u32),
    ToggleSecrets,
    CopyClip(usize),
    KillPid(u32),
    VolDown,
    VolUp,
    ToggleMute,
    ToggleTodo(usize),
    TogglePinNote(usize),
    SetSoundscape(crate::ambient::Soundscape),
    ToggleEyeCare,
    NextWallpaper,
    ToggleHoverOpen,
    ToggleAutostart,
    Toggle24h,
    ToggleNewYearBanner,
    ToggleDock,
    ToggleWheel,
    ToggleSticky,
}

#[derive(Clone, Debug)]
pub struct MacHit {
    pub rect: RectF,
    pub action: MacAction,
}

pub struct MacIslandState {
    pub size: SizeClass,
    pub tab: MacTab,
    pub track: Option<MacTrack>,
    pub vitals: MacVitals,
    pub widgets: MacWidgets,
    pub ambient: MacAmbient,
    pub weather: Option<MacWeather>,
    pub quotes: Vec<Quote>,
    pub radios: MacRadios,
    pub notes: Vec<MacNote>,
    pub clipboard: MacClipboard,
    pub procs: Vec<MacProc>,
    pub settings: MacSettings,
    pub volume: f32,
    pub muted: bool,
    pub search_open: bool,
    pub search_query: String,
    pub palette_query: String,
    pub cal_year: i32,
    pub cal_month: u32,
    pub todos: Vec<TodoItem>,
    pub hits: Vec<MacHit>,
}

impl Default for MacIslandState {
    fn default() -> Self {
        let now = Local::now();
        Self {
            size: SizeClass::Idle,
            tab: MacTab::Music,
            track: None,
            vitals: MacVitals::default(),
            widgets: MacWidgets::default(),
            ambient: MacAmbient::default(),
            weather: None,
            quotes: Vec::new(),
            radios: MacRadios::default(),
            notes: load_notes(),
            clipboard: MacClipboard::default(),
            procs: Vec::new(),
            settings: load_settings(),
            volume: 0.65,
            muted: false,
            search_open: false,
            search_query: String::new(),
            palette_query: String::new(),
            cal_year: now.year(),
            cal_month: now.month(),
            todos: load_todos(),
            hits: Vec::new(),
        }
    }
}

impl MacIslandState {
    pub fn target_size(&self) -> SizeClass {
        if self.size == SizeClass::Expanded {
            SizeClass::Expanded
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            SizeClass::Music
        } else {
            SizeClass::Idle
        }
    }

    pub fn wants_keyboard(&self) -> bool {
        self.size == SizeClass::Expanded && (self.tab == MacTab::Search || self.search_open)
    }

    pub fn on_char(&mut self, c: char) -> bool {
        if !self.wants_keyboard() || c.is_control() {
            return false;
        }
        if self.tab == MacTab::Search {
            self.palette_query.push(c);
        } else if self.search_open {
            self.search_query.push(c);
        }
        true
    }

    pub fn on_backspace(&mut self) -> bool {
        if !self.wants_keyboard() {
            return false;
        }
        if self.tab == MacTab::Search {
            self.palette_query.pop();
        } else if self.search_open {
            self.search_query.pop();
        }
        true
    }

    pub fn render(&mut self, c: &mut Canvas, w: f32, h: f32) {
        c.clear();
        self.hits.clear();
        let rad = if self.size == SizeClass::Expanded { 24.0 } else { h / 2.0 };
        c.round_rect(RectF { x: 0.0, y: 0.0, w, h }, rad, SURFACE);
        c.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: w - 1.0, h: h - 1.0 }, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));

        if self.size != SizeClass::Expanded {
            self.draw_closed(c, w, h);
            return;
        }
        self.draw_expanded(c, w, h);
    }

    fn draw_closed(&mut self, c: &mut Canvas, w: f32, h: f32) {
        let fmt = if self.settings.use_24h { "%H:%M" } else { "%I:%M %p" };
        let now = Local::now().format(fmt).to_string();
        if let Some(t) = &self.track
            && t.playing
        {
            c.circle(16.0, h / 2.0, 5.0, GREEN);
            c.text(&t.title, RectF { x: 28.0, y: 0.0, w: w - 104.0, h }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
            c.text(&now, RectF { x: w - 72.0, y: 0.0, w: 62.0, h }, &TextStyle { size: 11.5, color: SUBTEXT, align: Align::Right });
        } else if self.widgets.timer_running {
            c.circle(16.0, h / 2.0, 5.0, ACCENT);
            c.text(&self.widgets.formatted_timer(), RectF { x: 28.0, y: 0.0, w: 54.0, h }, &TextStyle { size: 12.0, color: ACCENT, align: Align::Left });
            c.text(&now, RectF { x: w - 76.0, y: 0.0, w: 66.0, h }, &TextStyle { size: 12.0, color: TEXT, align: Align::Right });
        } else {
            c.text(&now, RectF { x: 10.0, y: 0.0, w: w - 20.0, h }, &TextStyle { size: 12.5, color: TEXT, align: Align::Center });
        }
        self.hits.push(MacHit { rect: RectF { x: 0.0, y: 0.0, w, h }, action: MacAction::Expand });
    }

    fn draw_expanded(&mut self, c: &mut Canvas, w: f32, h: f32) {
        let tabs = [
            (MacTab::Music, "Music"),
            (MacTab::Search, "Search"),
            (MacTab::Calendar, "Cal"),
            (MacTab::Todo, "Todo"),
            (MacTab::Notes, "Notes"),
            (MacTab::Widgets, "Today"),
            (MacTab::Markets, "Mkts"),
            (MacTab::Radios, "Net"),
            (MacTab::Clipboard, "Clip"),
            (MacTab::Tasks, "Tasks"),
            (MacTab::Vitals, "Vital"),
            (MacTab::Controls, "Vol"),
            (MacTab::Settings, "Prefs"),
        ];
        let mut tx = 14.0;
        for (tab, label) in tabs {
            let tw = (c.text_width(label, 11.0) + 12.0).ceil();
            if tx + tw > w - 44.0 { break; }
            let r = RectF { x: tx, y: 12.0, w: tw, h: 24.0 };
            let active = self.tab == tab;
            c.round_rect(r, 12.0, if active { ACCENT } else { CARD });
            c.text(label, r, &TextStyle { size: 11.0, color: TEXT, align: Align::Center });
            self.hits.push(MacHit { rect: r, action: MacAction::SelectTab(tab) });
            tx += tw + 5.0;
        }
        let close_r = RectF { x: w - 38.0, y: 12.0, w: 24.0, h: 24.0 };
        c.round_rect(close_r, 12.0, CARD);
        c.text("×", close_r, &TextStyle { size: 14.0, color: SUBTEXT, align: Align::Center });
        self.hits.push(MacHit { rect: close_r, action: MacAction::Collapse });

        let body = RectF { x: 14.0, y: 46.0, w: w - 28.0, h: h - 58.0 };
        match self.tab {
            MacTab::Music => draw_music_tab(self, c, body),
            MacTab::Search => draw_search_tab(self, c, body),
            MacTab::Calendar => draw_calendar_tab(self, c, body),
            MacTab::Todo => draw_todo_tab(self, c, body),
            MacTab::Notes => draw_notes_tab(self, c, body),
            MacTab::Widgets => draw_widgets_tab(self, c, body),
            MacTab::Markets => draw_markets_tab(self, c, body),
            MacTab::Radios => draw_radios_tab(self, c, body),
            MacTab::Clipboard => draw_clipboard_tab(self, c, body),
            MacTab::Tasks => draw_tasks_tab(self, c, body),
            MacTab::Vitals => draw_vitals_tab(self, c, body),
            MacTab::Controls => draw_controls_tab(self, c, body),
            MacTab::Settings => draw_settings_tab(self, c, body),
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<MacAction> {
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_music_tab_renders_and_emits_control_hits() {
        let mut st = MacIslandState {
            size: SizeClass::Expanded,
            track: Some(MacTrack { app: "Spotify".into(), title: "Track".into(), artist: "Artist".into(), playing: true, shuffling: false, repeating: false }),
            ..Default::default()
        };
        let mut c = Canvas::new(620.0, 260.0, 1.0).unwrap();
        st.render(&mut c, 620.0, 260.0);
        assert!(st.hits.iter().any(|h| h.action == MacAction::PlayPause));
        assert!(st.hits.iter().any(|h| h.action == MacAction::ToggleSearch));
        assert!(st.hits.iter().any(|h| h.action == MacAction::Collapse));
        assert!(st.hits.iter().any(|h| h.action == MacAction::SelectTab(MacTab::Settings)));
    }
}
