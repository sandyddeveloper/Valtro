//! Unscrollable Pill/Taskbar-styled Bluetooth & Peripheral Battery Grid.

use super::audio::set_default_output;
use super::bluetooth::set_connected;
use super::bt_grid::{BtPeripheral, classic_with_batteries, fast_snapshot, snapshot};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, draw_tile_surface, faint, text_style};

const C_OK: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);
const C_LOW: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum BtGridAction {
    Refresh,
    OpenSettings,
    ToggleConn(String, bool),
    SetAudio(String),
}

#[derive(Default)]
pub struct BtGridPanel {
    list: Vec<BtPeripheral>,
    busy: bool,
    note: Option<String>,
}

impl BtGridPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn poll(&mut self, tx: &crate::events::EventSender) {
        if self.busy { return; }
        self.busy = true;
        let tx2 = tx.clone();
        crate::net::spawn("bt-grid", move || {
            tx2.send(AppEvent::BtGrid(fast_snapshot()));
            tx2.send(AppEvent::BtGrid(classic_with_batteries()));
            tx2.send(AppEvent::BtGrid(snapshot()));
        });
    }
}

impl Panel for BtGridPanel {
    fn id(&self) -> PanelId { PanelId::BtGrid }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.note = None;
        self.poll(ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = draw_tile_surface(p, area);
        let chip = TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) };
        p.text(tr("Bluetooth & Peripherals"), RectF { w: inner.w - 114.0, h: 20.0, ..inner }, &text_style(12.5, 600, theme.text));
        let bt_btn = RectF { x: inner.x + inner.w - 112.0, y: inner.y - 1.0, w: 50.0, h: 22.0 };
        p.round_rect(bt_btn, 8.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(bt_btn, 8.0);
        p.text(tr("Pair"), bt_btn, &chip);
        hits.push(HitRegion { rect: bt_btn, action: Action::BtGrid(BtGridAction::OpenSettings), drag: false });

        let rf = RectF { x: inner.x + inner.w - 58.0, y: inner.y - 1.0, w: 58.0, h: 22.0 };
        p.round_rect(rf, 8.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(rf, 8.0);
        p.text(if self.busy && self.list.is_empty() { tr("Loading…") } else { tr("Refresh") }, rf, &chip);
        hits.push(HitRegion { rect: rf, action: Action::BtGrid(BtGridAction::Refresh), drag: false });

        let mut y = inner.y + 28.0;
        let row_h = 36.0;
        let gap = 5.0;
        for d in &self.list {
            if y + row_h > inner.y + inner.h + 1.0 { break; }
            let row = RectF { x: inner.x, y, w: inner.w, h: row_h };
            p.round_rect(row, 10.0, faint(theme.text, 0x0E));
            p.icon(d.kind.glyph(), RectF { x: row.x + 8.0, y: row.y, w: 20.0, h: row.h }, 14.0, if d.connected { C_OK } else { theme.subtext });
            let sub = match (d.connected, d.battery) {
                (true, Some(pct)) => format!("{pct}%"),
                (true, None) => tr("Connected · No battery sensor").into(),
                (false, _) if !d.audio => tr("Standby · Auto on input").into(),
                (false, _) => tr("Disconnected").into(),
            };
            let btn_reserve = if d.audio { if d.audio_endpoint_id.is_some() { 108.0 } else { 60.0 } } else { 8.0 };
            let name_w = (row.w - 34.0 - btn_reserve).max(60.0);
            p.text(&d.name, RectF { x: row.x + 32.0, y: row.y + 2.0, w: name_w, h: 16.0 }, &TextStyle { ellipsis: true, ..text_style(11.5, 600, theme.text) });
            let sub_col = d.battery.is_some_and(|b| b <= 20).then_some(C_LOW).unwrap_or(theme.subtext);
            p.text(&sub, RectF { x: row.x + 32.0, y: row.y + 18.0, w: name_w, h: 14.0 }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, sub_col) });
            if let Some(pct) = d.battery {
                p.progress(RectF { x: row.x + 32.0, y: row.y + 32.0, w: 56.0, h: 2.0 }, pct as f32 / 100.0, if pct <= 20 { C_LOW } else { C_OK });
            }
            if d.audio {
                let cb = RectF { x: row.x + row.w - 54.0, y: row.y + 7.0, w: 48.0, h: 22.0 };
                p.round_rect(cb, 7.0, faint(theme.text, BUTTON_ALPHA));
                p.light_as(cb, 7.0);
                p.text(if d.connected { tr("Drop") } else { tr("Join") }, cb, &chip);
                hits.push(HitRegion { rect: cb, action: Action::BtGrid(BtGridAction::ToggleConn(d.id.clone(), !d.connected)), drag: false });
                if let Some(ep) = &d.audio_endpoint_id {
                    let ab = RectF { x: cb.x - 48.0, y: row.y + 7.0, w: 44.0, h: 22.0 };
                    p.round_rect(ab, 7.0, Rgba(C_OK.0, C_OK.1, C_OK.2, if d.is_default_audio { 0x45 } else { 0x18 }));
                    p.light_as(ab, 7.0);
                    p.text(if d.is_default_audio { "✓ Out" } else { "Audio" }, ab, &chip);
                    hits.push(HitRegion { rect: ab, action: Action::BtGrid(BtGridAction::SetAudio(ep.clone())), drag: false });
                }
            }
            y += row_h + gap;
        }
        if self.list.is_empty() {
            let msg = if self.busy { tr("Scanning Bluetooth devices…") } else { tr("No paired devices") };
            p.text(msg, RectF { y: inner.y + 42.0, h: 20.0, ..inner }, &text_style(11.5, 400, theme.subtext));
        }
        if let Some(n) = &self.note {
            p.text(n, RectF { y: inner.y + inner.h - 16.0, h: 16.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 600, C_LOW) });
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::BtGrid(act) = a else { return false };
        match act {
            BtGridAction::Refresh => { self.note = None; self.poll(ctx.tx); }
            BtGridAction::OpenSettings => crate::phone::bt_bridge::open_bluetooth_settings(),
            BtGridAction::ToggleConn(addr, on) => {
                let (addr, on, tx) = (addr.clone(), *on, ctx.tx.clone());
                crate::net::spawn("bt-conn", move || {
                    if let Err(e) = set_connected(&addr, on) {
                        tx.send(AppEvent::BtGridNotice(e));
                        crate::phone::bt_bridge::open_bluetooth_settings();
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        tx.send(AppEvent::BtGrid(fast_snapshot()));
                        tx.send(AppEvent::BtGrid(classic_with_batteries()));
                        tx.send(AppEvent::BtGrid(snapshot()));
                    }
                });
            }
            BtGridAction::SetAudio(id) => {
                if let crate::support::Support::Unsupported(e) = set_default_output(id) {
                    self.note = Some(e);
                } else {
                    self.note = Some(trf("Switched audio output", &[]));
                }
                let tx = ctx.tx.clone();
                crate::net::spawn("bt-audio-sw", move || tx.send(AppEvent::BtGrid(fast_snapshot())));
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::BtGrid(list) => { self.busy = false; self.list = list.clone(); true }
            AppEvent::BtGridNotice(msg) => { self.note = Some(msg.clone()); true }
            _ => false,
        }
    }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        let on: Vec<_> = self.list.iter().filter(|d| d.connected).collect();
        let value = on
            .iter()
            .find_map(|d| d.battery.map(|b| format!("{b}%")))
            .unwrap_or_else(|| {
                if !on.is_empty() {
                    trf("{} devices", &[&on.len()])
                } else if self.list.is_empty() {
                    tr("0 paired").into()
                } else {
                    trf("{} paired", &[&self.list.len()])
                }
            });
        let detail = on.first().map_or_else(String::new, |d| d.name.clone());
        Some(WheelSummary { value, detail, accent: C_OK })
    }
}
