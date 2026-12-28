//! Responsive `20-20-20` Eye Care & Hydration micro-break status card
//! (matches Top Island & Sidebar glass card proportions with uniform pill controls).

use super::eyecare::{EyeAction, EyeCareView};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, draw_tile_surface, faint, text_style};

const C_MINT: Rgba = Rgba(0x30, 0xD1, 0x58, 0xFF);
const C_WARN: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);

#[derive(Default)]
pub struct EyeCarePanel {
    view: Option<EyeCareView>,
}

impl EyeCarePanel {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Panel for EyeCarePanel {
    fn id(&self) -> PanelId { PanelId::EyeCare }

    fn on_open(&mut self, _ctx: &mut Ctx) {}
    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let inner = draw_tile_surface(p, area);
        p.text(tr("Eye Care (20-20-20)"), RectF { h: 18.0, ..inner }, &text_style(12.5, 600, theme.text));
        let chip = TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) };

        let Some(v) = &self.view else {
            p.text(tr("Enable Eye Care in Settings → Sidebar & Live"), RectF { y: inner.y + 26.0, h: 20.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
            return;
        };
        if !v.enabled {
            p.text(tr("Paused · Turn on in Settings → Sidebar & Live"), RectF { y: inner.y + 26.0, h: 20.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
            return;
        }
        let status = if v.in_break {
            trf("Look 20 ft away · {}s left", &[&v.break_left_s])
        } else if v.paused_busy {
            tr("Paused while in fullscreen / call").into()
        } else {
            trf("Next break in {}m · Water {}m", &[&((v.next_eye_s + 59) / 60), &((v.next_hydro_s + 59) / 60)])
        };
        let col = if v.in_break { C_MINT } else if v.paused_busy { C_WARN } else { theme.text };
        p.text(&status, RectF { y: inner.y + 24.0, h: 18.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 600, col) });

        let by = inner.y + inner.h - 24.0;
        let bw = ((inner.w - 12.0) / 3.0).max(52.0);
        let btns = [
            (if v.in_break { tr("Done") } else { tr("Break now") }, if v.in_break { EyeAction::DismissBreak } else { EyeAction::StartBreak }),
            (tr("+5m"), EyeAction::Snooze5m),
            (tr("Reset"), EyeAction::Reset),
        ];
        for (i, (label, act)) in btns.into_iter().enumerate() {
            let br = RectF { x: inner.x + i as f32 * (bw + 6.0), y: by, w: bw, h: 24.0 };
            p.round_rect(br, 8.0, faint(theme.text, BUTTON_ALPHA));
            p.light_as(br, 8.0);
            p.text(label, br, &chip);
            hits.push(HitRegion { rect: br, action: Action::Eye(act), drag: false });
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        if let Action::Eye(act) = a {
            ctx.tx.send(AppEvent::EyeAction(act.clone()));
            return true;
        }
        false
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if let AppEvent::EyeView(v) = e {
            self.view = Some(v.clone());
            return true;
        }
        false
    }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        let Some(v) = self.view.as_ref() else {
            return Some(WheelSummary { value: tr("Off").into(), detail: "20-20-20".into(), accent: C_WARN });
        };
        let (value, accent) = if !v.enabled { (tr("Off").into(), C_WARN) } else if v.in_break { (format!("{}s", v.break_left_s), C_MINT) } else { (format!("{}m", (v.next_eye_s + 59) / 60), C_MINT) };
        Some(WheelSummary { value, detail: "20-20-20".into(), accent })
    }
}
