//! Linux Dynamic Island UI rendered with `valtro-gfx`.

use chrono::Local;
use valtro_core::color::Rgba;
use valtro_core::geometry::{RectF, SizeClass};
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::clipboard::LinuxClipboard;
use crate::media::LinuxTrack;
use crate::palette::{LinuxCmd, filter_commands};
use crate::radios::LinuxRadios;
use crate::settings::LinuxSettings;
use crate::tasks::LinuxProc;
use crate::vitals::LinuxVitals;

const ACCENT: Rgba = Rgba(0xFF, 0x6B, 0x4A, 0xFF);
const TEXT: Rgba = Rgba(0xF5, 0xF5, 0xF7, 0xFF);
const SUBTEXT: Rgba = Rgba(0xA6, 0xA8, 0xB2, 0xFF);
const SURFACE: Rgba = Rgba(0x14, 0x15, 0x19, 0xCC);
const CARD: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x14);
const GREEN: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinuxTab {
    Music,
    Search,
    Vitals,
    Net,
    Clipboard,
    Tasks,
    Controls,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinuxAction {
    Expand,
    Collapse,
    SelectTab(LinuxTab),
    PlayPause,
    Prev,
    Next,
    Shuffle,
    Loop,
    OpenSpotify,
    RunCmd(LinuxCmd),
    VolDown,
    VolUp,
    ToggleMute,
    Toggle24h,
    ToggleHover,
    ToggleAutostart,
}

#[derive(Clone, Debug)]
pub struct LinuxHit {
    pub rect: RectF,
    pub action: LinuxAction,
}

pub struct LinuxIslandState {
    pub size: SizeClass,
    pub tab: LinuxTab,
    pub track: Option<LinuxTrack>,
    pub vitals: LinuxVitals,
    pub radios: LinuxRadios,
    pub clipboard: LinuxClipboard,
    pub procs: Vec<LinuxProc>,
    pub settings: LinuxSettings,
    pub volume: f32,
    pub muted: bool,
    pub query: String,
    pub hits: Vec<LinuxHit>,
}

impl Default for LinuxIslandState {
    fn default() -> Self {
        Self {
            size: SizeClass::Idle,
            tab: LinuxTab::Music,
            track: None,
            vitals: LinuxVitals::default(),
            radios: LinuxRadios::default(),
            clipboard: LinuxClipboard::default(),
            procs: Vec::new(),
            settings: LinuxSettings::default(),
            volume: 0.65,
            muted: false,
            query: String::new(),
            hits: Vec::new(),
        }
    }
}

impl LinuxIslandState {
    pub fn render(&mut self, c: &mut Canvas, w: f32, h: f32) {
        c.clear();
        self.hits.clear();
        let rad = if self.size == SizeClass::Expanded { 24.0 } else { h / 2.0 };
        c.round_rect(RectF { x: 0.0, y: 0.0, w, h }, rad, SURFACE);
        c.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: w - 1.0, h: h - 1.0 }, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));

        if self.size != SizeClass::Expanded {
            let fmt = if self.settings.use_24h { "%H:%M" } else { "%I:%M %p" };
            let now = Local::now().format(fmt).to_string();
            if let Some(t) = &self.track && t.playing {
                c.circle(16.0, h / 2.0, 5.0, GREEN);
                c.text(&t.title, RectF { x: 28.0, y: 0.0, w: w - 104.0, h }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
                c.text(&now, RectF { x: w - 72.0, y: 0.0, w: 62.0, h }, &TextStyle { size: 11.5, color: SUBTEXT, align: Align::Right });
            } else {
                c.text(&now, RectF { x: 10.0, y: 0.0, w: w - 20.0, h }, &TextStyle { size: 12.5, color: TEXT, align: Align::Center });
            }
            self.hits.push(LinuxHit { rect: RectF { x: 0.0, y: 0.0, w, h }, action: LinuxAction::Expand });
            return;
        }

        let tabs = [
            (LinuxTab::Music, "Music"),
            (LinuxTab::Search, "Search"),
            (LinuxTab::Vitals, "Vitals"),
            (LinuxTab::Net, "Net"),
            (LinuxTab::Clipboard, "Clip"),
            (LinuxTab::Tasks, "Tasks"),
            (LinuxTab::Controls, "Sound"),
            (LinuxTab::Settings, "Prefs"),
        ];
        let mut tx = 14.0;
        for (tab, label) in tabs {
            let tw = (c.text_width(label, 11.5) + 14.0).ceil();
            let r = RectF { x: tx, y: 12.0, w: tw, h: 24.0 };
            c.round_rect(r, 12.0, if self.tab == tab { ACCENT } else { CARD });
            c.text(label, r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
            self.hits.push(LinuxHit { rect: r, action: LinuxAction::SelectTab(tab) });
            tx += tw + 6.0;
        }
        let close_r = RectF { x: w - 38.0, y: 12.0, w: 24.0, h: 24.0 };
        c.round_rect(close_r, 12.0, CARD);
        c.text("×", close_r, &TextStyle { size: 14.0, color: SUBTEXT, align: Align::Center });
        self.hits.push(LinuxHit { rect: close_r, action: LinuxAction::Collapse });

        let b = RectF { x: 14.0, y: 46.0, w: w - 28.0, h: h - 58.0 };
        c.round_rect(b, 16.0, CARD);
        match self.tab {
            LinuxTab::Music => {
                if let Some(t) = self.track.clone() {
                    c.text(&t.title, RectF { x: b.x + 16.0, y: b.y + 16.0, w: b.w - 32.0, h: 24.0 }, &TextStyle { size: 16.0, color: TEXT, align: Align::Left });
                    c.text(&format!("{} · {}", t.artist, t.app), RectF { x: b.x + 16.0, y: b.y + 44.0, w: b.w - 32.0, h: 20.0 }, &TextStyle { size: 13.0, color: ACCENT, align: Align::Left });
                    let mut x = b.x + 16.0;
                    for (lbl, act) in [("Prev", LinuxAction::Prev), (if t.playing { "Pause" } else { "Play" }, LinuxAction::PlayPause), ("Next", LinuxAction::Next), ("Shuffle", LinuxAction::Shuffle), ("Loop", LinuxAction::Loop)] {
                        let r = RectF { x, y: b.y + 84.0, w: 68.0, h: 28.0 };
                        c.round_rect(r, 14.0, Rgba(0xFF, 0xFF, 0xFF, 0x1E));
                        c.text(lbl, r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
                        self.hits.push(LinuxHit { rect: r, action: act });
                        x += 76.0;
                    }
                } else {
                    let btn = RectF { x: b.x + (b.w - 140.0) / 2.0, y: b.y + 64.0, w: 140.0, h: 34.0 };
                    c.round_rect(btn, 17.0, GREEN);
                    c.text("Open Spotify", btn, &TextStyle { size: 13.0, color: TEXT, align: Align::Center });
                    self.hits.push(LinuxHit { rect: btn, action: LinuxAction::OpenSpotify });
                }
            }
            LinuxTab::Search => {
                for (i, (title, cmd)) in filter_commands(&self.query).into_iter().take(4).enumerate() {
                    let r = RectF { x: b.x + 12.0, y: b.y + 14.0 + i as f32 * 36.0, w: b.w - 24.0, h: 30.0 };
                    c.round_rect(r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x12));
                    c.text(title, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, &TextStyle { size: 12.5, color: TEXT, align: Align::Left });
                    self.hits.push(LinuxHit { rect: r, action: LinuxAction::RunCmd(cmd) });
                }
            }
            LinuxTab::Vitals => {
                let batt = self.vitals.battery_pct.map_or("AC / Desktop".into(), |p| format!("{p}%"));
                c.text(&format!("Battery: {batt}"), RectF { x: b.x + 16.0, y: b.y + 20.0, w: b.w - 32.0, h: 24.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Left });
                c.text(&format!("Memory: {:.1} / {:.1} GB", self.vitals.mem_used_gb, self.vitals.mem_total_gb), RectF { x: b.x + 16.0, y: b.y + 54.0, w: b.w - 32.0, h: 24.0 }, &TextStyle { size: 14.0, color: SUBTEXT, align: Align::Left });
            }
            LinuxTab::Net => {
                c.text(&format!("Wi-Fi: {}", self.radios.wifi_ssid), RectF { x: b.x + 16.0, y: b.y + 20.0, w: b.w - 32.0, h: 24.0 }, &TextStyle { size: 13.5, color: TEXT, align: Align::Left });
            }
            LinuxTab::Clipboard => {
                for (i, item) in self.clipboard.items.iter().take(4).enumerate() {
                    c.text(&item.text, RectF { x: b.x + 14.0, y: b.y + 14.0 + i as f32 * 34.0, w: b.w - 28.0, h: 28.0 }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
                }
            }
            LinuxTab::Tasks => {
                for (i, p) in self.procs.iter().take(4).enumerate() {
                    c.text(&format!("{} — {:.1}% · {} MB", p.name, p.cpu_pct, p.mem_mb), RectF { x: b.x + 14.0, y: b.y + 14.0 + i as f32 * 34.0, w: b.w - 28.0, h: 28.0 }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
                }
            }
            LinuxTab::Controls => {
                let mut x = b.x + 16.0;
                for (lbl, act) in [("-10%", LinuxAction::VolDown), ("Mute", LinuxAction::ToggleMute), ("+10%", LinuxAction::VolUp)] {
                    let r = RectF { x, y: b.y + 40.0, w: 84.0, h: 32.0 };
                    c.round_rect(r, 16.0, Rgba(0xFF, 0xFF, 0xFF, 0x1E));
                    c.text(lbl, r, &TextStyle { size: 12.5, color: TEXT, align: Align::Center });
                    self.hits.push(LinuxHit { rect: r, action: act });
                    x += 94.0;
                }
            }
            LinuxTab::Settings => {
                for (i, (lbl, act)) in [("Open on hover", LinuxAction::ToggleHover), ("Autostart", LinuxAction::ToggleAutostart), ("24h Clock", LinuxAction::Toggle24h)].into_iter().enumerate() {
                    let r = RectF { x: b.x + 14.0, y: b.y + 16.0 + i as f32 * 40.0, w: 200.0, h: 32.0 };
                    c.round_rect(r, 12.0, Rgba(0xFF, 0xFF, 0xFF, 0x16));
                    c.text(lbl, r, &TextStyle { size: 12.5, color: TEXT, align: Align::Center });
                    self.hits.push(LinuxHit { rect: r, action: act });
                }
            }
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<LinuxAction> {
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_island_renders_and_emits_hits() {
        let mut st = LinuxIslandState { size: SizeClass::Expanded, ..Default::default() };
        let mut c = Canvas::new(580.0, 250.0, 1.0).unwrap();
        st.render(&mut c, 580.0, 250.0);
        assert!(st.hits.iter().any(|h| h.action == LinuxAction::Collapse));
        assert!(st.hits.iter().any(|h| h.action == LinuxAction::SelectTab(LinuxTab::Vitals)));
    }
}
