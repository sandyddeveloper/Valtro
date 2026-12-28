//! Unscrollable Pill/Taskbar-styled Markets component (Gold, Silver, SENSEX, NIFTY 50, USD/INR).

use std::time::Instant;

use super::markets::{MarketsSnapshot, QuoteItem, WatchKind, fetch_all};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, draw_tile_surface, faint, text_style};

const C_UP: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);
const C_DOWN: Rgba = Rgba(0xFF, 0x55, 0x55, 0xFF);
const C_GOLD: Rgba = Rgba(0xF5, 0xB7, 0x00, 0xFF);
const C_SILVER: Rgba = Rgba(0xCB, 0xD5, 0xE1, 0xFF);
const C_IDX: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_FX: Rgba = Rgba(0xA7, 0x8B, 0xFA, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum MarketAction {
    Refresh,
}

#[derive(Default)]
pub struct MarketsPanel {
    snap: MarketsSnapshot,
    busy: bool,
    last_fetch: Option<Instant>,
}

impl MarketsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll(&mut self, tickers: &[String], sports: &[String], tx: &crate::events::EventSender) {
        if self.busy || (tickers.is_empty() && sports.is_empty()) { return; }
        self.busy = true;
        self.last_fetch = Some(Instant::now());
        let (t, s, tx2) = (tickers.to_vec(), sports.to_vec(), tx.clone());
        crate::net::spawn("markets-watch", move || {
            tx2.send(AppEvent::Markets(fetch_all(&t, &s)));
        });
    }
}

fn dot_color(q: &QuoteItem) -> Rgba {
    if q.symbol == "Gold" { C_GOLD }
    else if q.symbol == "Silver" { C_SILVER }
    else if q.kind == WatchKind::Fx { C_FX }
    else if q.kind == WatchKind::Index { C_IDX }
    else { C_UP }
}

fn draw_quote_row(p: &mut Painter, row: RectF, q: &QuoteItem, theme: &crate::config::Theme) {
    p.round_rect(row, 10.0, faint(theme.text, 0x0E));
    p.circle(row.x + 11.0, row.y + row.h / 2.0, 3.2, dot_color(q));
    p.text(&q.symbol, RectF { x: row.x + 20.0, y: row.y + 2.0, w: row.w * 0.44, h: 16.0 }, &text_style(12.0, 600, theme.text));
    p.text(&q.detail, RectF { x: row.x + 20.0, y: row.y + 17.0, w: row.w * 0.44, h: 14.0 }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });

    let val_x = row.x + row.w * 0.42;
    let val_w = row.w * 0.58 - 8.0;
    let val_y = if q.delta_pct.is_some() { row.y + 2.0 } else { row.y + 8.0 };
    p.text(&q.value, RectF { x: val_x, y: val_y, w: val_w, h: 16.0 }, &TextStyle { size: 12.0, weight: 700, color: theme.text, mono: true, align: Align::Right, ..TextStyle::default() });
    if let Some(d) = q.delta_pct {
        let dc = if d >= 0.0 { C_UP } else { C_DOWN };
        p.text(&format!("{d:+.2}%"), RectF { x: val_x, y: row.y + 17.0, w: val_w, h: 14.0 }, &TextStyle { size: 11.0, weight: 600, color: dc, mono: true, align: Align::Right, ..TextStyle::default() });
    }
}

impl Panel for MarketsPanel {
    fn id(&self) -> PanelId { PanelId::Markets }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.last_fetch.is_none_or(|t| t.elapsed().as_secs() >= ctx.cfg.markets.refresh_sec.max(30) as u64) {
            self.poll(&ctx.cfg.markets.tickers, &ctx.cfg.markets.sports, ctx.tx);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = draw_tile_surface(p, area);
        let head = RectF { h: 20.0, ..inner };
        p.text(tr("Markets"), RectF { w: inner.w - 64.0, ..head }, &text_style(12.5, 600, theme.text));
        let rf = RectF { x: inner.x + inner.w - 58.0, y: inner.y - 1.0, w: 58.0, h: 22.0 };
        p.round_rect(rf, 8.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(rf, 8.0);
        p.text(if self.busy { tr("Loading…") } else { tr("Refresh") }, rf, &TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) });
        hits.push(HitRegion { rect: rf, action: Action::Markets(MarketAction::Refresh), drag: false });

        let top_y = inner.y + 28.0;
        let two_col = inner.w >= 430.0;
        let col_w = if two_col { (inner.w - 8.0) / 2.0 } else { inner.w };
        let row_h = 34.0;
        let gap = 5.0;
        for (i, q) in self.snap.quotes.iter().chain(self.snap.scores.iter()).enumerate() {
            let (rx, ry) = if two_col {
                (inner.x + (i % 2) as f32 * (col_w + 8.0), top_y + (i / 2) as f32 * (row_h + gap))
            } else {
                (inner.x, top_y + i as f32 * (row_h + gap))
            };
            if ry + row_h > inner.y + inner.h + 1.0 { break; }
            draw_quote_row(p, RectF { x: rx, y: ry, w: col_w, h: row_h }, q, &theme);
        }
        if self.snap.quotes.is_empty() && self.snap.scores.is_empty() {
            let msg = self.snap.error.as_deref().unwrap_or(if self.busy { tr("Loading quotes…") } else { tr("Press Refresh or add tickers in [markets]") });
            p.text(msg, RectF { y: top_y + 12.0, h: 20.0, ..inner }, &text_style(11.5, 400, if self.snap.error.is_some() { C_DOWN } else { theme.subtext }));
        } else if let Some(err) = &self.snap.error {
            p.text(err, RectF { y: inner.y + inner.h - 15.0, h: 15.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 600, C_DOWN) });
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        if matches!(a, Action::Markets(MarketAction::Refresh)) {
            self.busy = false;
            self.poll(&ctx.cfg.markets.tickers, &ctx.cfg.markets.sports, ctx.tx);
            return true;
        }
        false
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if let AppEvent::Markets(s) = e {
            self.busy = false;
            self.snap = s.clone();
            return true;
        }
        false
    }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        let q = self.snap.quotes.first().or(self.snap.scores.first())?;
        let d = q.delta_pct.map_or_else(|| q.symbol.clone(), |v| format!("{} {:+.1}%", q.symbol, v));
        Some(WheelSummary { value: q.value.clone(), detail: d, accent: dot_color(q) })
    }
}
