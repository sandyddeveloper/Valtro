//! Closed-pill live chips for Active Downloads/Copies, Pinned Note, GitHub CI, and Markets Ticker.
//! Shares measurement & rendering logic with `pill_fit.rs` so the closed pill auto-resizes with zero truncation.

use crate::config::{IslandCfg, Rgba, Theme};
use crate::layout::{RectF, SizeClass};
use crate::notes::panel::NoteAction;
use crate::tools::transfers::{TransferHud, format_rate};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const C_DL: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_DONE: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);
const C_CI: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);

#[derive(Clone, Debug)]
pub(super) struct SuiteChip {
    pub text: String,
    pub color: Rgba,
    pub click: Option<Action>,
    pub close: Option<Action>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SuitePillInput {
    pub note: Option<(String, bool)>,
    pub download: Option<TransferHud>,
    pub ci: Option<(String, bool)>,
    pub markets: Option<String>,
}

pub(super) fn active_chips(cfg: &IslandCfg, inp: &SuitePillInput, busy: bool) -> Vec<SuiteChip> {
    let mut out = Vec::new();
    if cfg.pill_downloads
        && let Some(dl) = &inp.download
    {
        match dl {
            TransferHud::Active { name, done_bytes, pct, bps, .. } => {
                let short: String = name.chars().take(12).collect();
                let txt = match pct {
                    Some(p) => format!("⬇ {short} {p}% · {}", format_rate(*bps)),
                    None => format!("⬇ {:.1} MB · {}", *done_bytes as f64 / 1_048_576.0, format_rate(*bps)),
                };
                out.push(SuiteChip { text: txt, color: C_DL, click: None, close: Some(Action::DownloadDismiss) });
            }
            TransferHud::Ready { name, path, .. } => {
                let short: String = name.chars().take(14).collect();
                out.push(SuiteChip {
                    text: format!("✓ {short}"),
                    color: C_DONE,
                    click: Some(Action::DownloadOpen(path.clone())),
                    close: Some(Action::DownloadDismiss),
                });
            }
        }
    }
    if !busy && cfg.pill_note
        && let Some((title, copied)) = &inp.note
    {
        let short: String = title.chars().take(16).collect();
        let txt = if *copied { "✓ Copied".into() } else { format!("📌 {short}") };
        out.push(SuiteChip {
            text: txt,
            color: if *copied { C_DONE } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) },
            click: Some(Action::Note(NoteAction::CopyPinned)),
            close: Some(Action::Note(NoteAction::UnpinPinned)),
        });
    }
    if out.len() < 2 && !busy {
        if cfg.pill_ci && let Some((summary, building)) = &inp.ci {
            let short: String = summary.chars().take(20).collect();
            out.push(SuiteChip { text: short, color: if *building { C_CI } else { C_DONE }, click: None, close: None });
        } else if cfg.pill_markets && let Some(m) = &inp.markets {
            let short: String = m.chars().take(18).collect();
            out.push(SuiteChip { text: short, color: C_DL, click: None, close: None });
        }
    }
    out
}

fn chip_style(c: Rgba) -> TextStyle {
    TextStyle { size: 9.5, weight: 600, color: c, align: Align::Center, ..TextStyle::default() }
}

fn chip_width(measure: &dyn Fn(&str, &TextStyle) -> f32, c: &SuiteChip) -> f32 {
    let tw = measure(&c.text, &chip_style(c.color)).ceil() + 10.0;
    let xw = if c.close.is_some() { 14.0 } else { 0.0 };
    (tw + xw).max(36.0)
}

pub(super) fn suite_reserve(measure: impl Fn(&str, &TextStyle) -> f32, cfg: &IslandCfg, size: SizeClass, inp: &SuitePillInput, busy: bool) -> f32 {
    if !matches!(size, SizeClass::Idle | SizeClass::Collapsed) {
        return 0.0;
    }
    let chips = active_chips(cfg, inp, busy);
    chips.iter().map(|c| chip_width(&measure, c) + 6.0).sum()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_closed_extras(
    p: &mut Painter,
    full: RectF,
    size: SizeClass,
    theme: &Theme,
    vitals: Option<&crate::panels::VitalsHud>,
    cfg: &IslandCfg,
    inp: &SuitePillInput,
    busy: bool,
    hits: &mut Vec<HitRegion>,
) -> RectF {
    let area = super::pill_vitals::draw_closed_vitals_badge(p, full, size, theme, vitals, busy, hits);
    draw_suite_chips(p, area, cfg, size, theme, inp, busy, hits)
}

pub(super) fn draw_suite_chips(
    p: &mut Painter,
    mut area: RectF,
    cfg: &IslandCfg,
    size: SizeClass,
    theme: &Theme,
    inp: &SuitePillInput,
    busy: bool,
    hits: &mut Vec<HitRegion>,
) -> RectF {
    if !matches!(size, SizeClass::Idle | SizeClass::Collapsed) {
        return area;
    }
    let cy = area.y + area.h / 2.0;
    for ch in active_chips(cfg, inp, busy) {
        let col = if ch.color == Rgba(0xFF, 0xFF, 0xFF, 0xFF) { theme.text } else { ch.color };
        let w = chip_width(&|s, st| p.text_width(s, st), &ch).min((area.w - 42.0).max(36.0));
        if w < 36.0 || area.w < w + 40.0 { break; }
        let x = area.x + area.w - w - 4.0;
        let r = RectF { x, y: cy - 8.0, w, h: 16.0 };
        p.round_rect(r, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
        let xw = if ch.close.is_some() { 14.0 } else { 0.0 };
        let txt_r = RectF { w: (w - xw).max(12.0), ..r };
        p.text(&ch.text, txt_r, &chip_style(col));
        if let Some(act) = ch.click {
            hits.push(HitRegion { rect: txt_r, action: act, drag: false });
        }
        if let Some(cls) = ch.close {
            let xr = RectF { x: r.x + r.w - 14.0, w: 14.0, ..r };
            p.text("×", xr, &chip_style(theme.subtext));
            hits.push(HitRegion { rect: xr, action: cls, drag: false });
        }
        area.w = (r.x - area.x - 4.0).max(0.0);
    }
    area
}
