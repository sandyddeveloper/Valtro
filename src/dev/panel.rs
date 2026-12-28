//! Responsive Developer Hub: Localhost Listening Ports, Dev Toolbox (Eyedropper/UUID/Epoch/JSON/B64),
//! and GitHub Actions CI Watcher (works cleanly in Top Island or Left/Right Sidebar).

use std::time::Instant;

use super::eyedropper;
use super::github_ci::{self, CiSnapshot};
use super::ports::{ListeningPort, kill_pid, list_listening_ports, open_localhost};
use super::toolbox::{base64_decode_text, base64_encode, format_timestamp, now_unix_secs, pretty_json, rgb_to_hsl, uuid_v4};
use crate::clipboard::watch::{Payload, read_text, write as clip_write};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, GAP, draw_tile_surface, faint, text_style};

const C_OK: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);
const C_WARN: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);
const C_ERR: Rgba = Rgba(0xFF, 0x55, 0x55, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum DevAction {
    RefreshPorts,
    OpenPort(u16),
    KillPort(u32),
    PickColor,
    CopyColorFmt(u8),
    GenUuid,
    CopyEpoch,
    PrettyJson,
    ToggleBase64,
    RefreshCi,
    OpenCiRun(String),
}

#[derive(Default)]
pub struct DevPanel {
    ports: Vec<ListeningPort>,
    ci: CiSnapshot,
    picked: Option<(u8, u8, u8)>,
    armed_kill: Option<(u32, Instant)>,
    status: Option<String>,
    ports_busy: bool,
    ci_busy: bool,
    last_ci_poll: Option<Instant>,
}

impl DevPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ci_summary(&self) -> Option<(String, bool)> {
        let r = self.ci.runs.first()?;
        Some((r.summary(), r.is_building()))
    }

    fn poll_ports(&mut self, tx: &crate::events::EventSender) {
        if self.ports_busy { return; }
        self.ports_busy = true;
        let tx2 = tx.clone();
        crate::net::spawn("dev-ports", move || {
            tx2.send(AppEvent::DevPorts(list_listening_ports()));
        });
    }

    pub fn poll_ci(&mut self, repos: &[String], token: &str, tx: &crate::events::EventSender) {
        if self.ci_busy || repos.is_empty() { return; }
        self.ci_busy = true;
        self.last_ci_poll = Some(Instant::now());
        let (r, tok, tx2) = (repos.to_vec(), token.to_string(), tx.clone());
        crate::net::spawn("dev-ci", move || {
            tx2.send(AppEvent::GitHubCi(github_ci::fetch_repos(&r, &tok)));
        });
    }

    fn draw_ports(&self, p: &mut Painter, r: RectF, theme: &crate::config::Theme, hits: &mut Vec<HitRegion>) {
        let inner = draw_tile_surface(p, r);
        let chip = TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) };
        p.text(tr("Listening Ports"), RectF { w: inner.w - 64.0, h: 18.0, ..inner }, &text_style(12.5, 600, theme.text));
        let rf = RectF { x: inner.x + inner.w - 58.0, y: inner.y - 1.0, w: 58.0, h: 22.0 };
        p.round_rect(rf, 8.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(rf, 8.0);
        p.text(tr("Refresh"), rf, &chip);
        hits.push(HitRegion { rect: rf, action: Action::Dev(DevAction::RefreshPorts), drag: false });

        let mut y = inner.y + 26.0;
        let max_rows = ((inner.h - 28.0) / 24.0).floor().max(1.0) as usize;
        for pt in self.ports.iter().take(max_rows) {
            let row = RectF { x: inner.x, y, w: inner.w, h: 22.0 };
            let tag_c = if pt.is_dev { theme.accent } else { theme.subtext };
            let txt = format!(":{} · {}", pt.port, pt.process.trim_end_matches(".exe"));
            p.text(&txt, RectF { w: row.w - 88.0, ..row }, &TextStyle { size: 11.0, weight: if pt.is_dev { 600 } else { 400 }, color: tag_c, mono: true, ellipsis: true, ..TextStyle::default() });
            let ob = RectF { x: row.x + row.w - 84.0, y: row.y + 1.0, w: 40.0, h: 20.0 };
            p.round_rect(ob, 7.0, faint(theme.text, BUTTON_ALPHA));
            p.light_as(ob, 7.0);
            p.text(tr("Open"), ob, &chip);
            hits.push(HitRegion { rect: ob, action: Action::Dev(DevAction::OpenPort(pt.port)), drag: false });

            let armed = self.armed_kill.is_some_and(|(id, t)| id == pt.pid && t.elapsed().as_secs() < 3);
            let kb = RectF { x: row.x + row.w - 40.0, y: row.y + 1.0, w: 40.0, h: 20.0 };
            p.round_rect(kb, 7.0, faint(C_ERR, if armed { 0x55 } else { 0x22 }));
            p.light_as(kb, 7.0);
            p.text(if armed { tr("Sure?") } else { tr("Kill") }, kb, &TextStyle { color: C_ERR, ..chip });
            hits.push(HitRegion { rect: kb, action: Action::Dev(DevAction::KillPort(pt.pid)), drag: false });
            y += 24.0;
        }
        if self.ports.is_empty() {
            let msg = if self.ports_busy { tr("Scanning ports…") } else { tr("No listening ports") };
            p.text(msg, RectF { x: inner.x, y, w: inner.w, h: 20.0 }, &text_style(11.5, 400, theme.subtext));
        }
    }

    fn draw_tools_and_ci(&self, p: &mut Painter, r: RectF, theme: &crate::config::Theme, hits: &mut Vec<HitRegion>) {
        let inner = draw_tile_surface(p, r);
        let chip = TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) };
        p.text(tr("Dev Toolbox & CI"), RectF { w: inner.w, h: 18.0, ..inner }, &text_style(12.5, 600, theme.text));

        let tools = [(tr("Eyedropper"), DevAction::PickColor), ("UUID", DevAction::GenUuid), ("Unix", DevAction::CopyEpoch), ("JSON", DevAction::PrettyJson), ("B64", DevAction::ToggleBase64)];
        let bw = ((inner.w - 16.0) / 5.0).max(34.0);
        for (i, (lbl, act)) in tools.into_iter().enumerate() {
            let br = RectF { x: inner.x + i as f32 * (bw + 4.0), y: inner.y + 24.0, w: bw, h: 24.0 };
            p.round_rect(br, 8.0, faint(theme.text, BUTTON_ALPHA));
            p.light_as(br, 8.0);
            p.text(lbl, br, &chip);
            hits.push(HitRegion { rect: br, action: Action::Dev(act), drag: false });
        }

        let mut cy = inner.y + 54.0;
        if let Some((rc, gc, bc)) = self.picked {
            p.round_rect(RectF { x: inner.x, y: cy + 2.0, w: 16.0, h: 16.0 }, 5.0, Rgba(rc, gc, bc, 0xFF));
            let hex = format!("#{rc:02X}{gc:02X}{bc:02X}");
            let (h, s, l) = rgb_to_hsl(rc, gc, bc);
            let chips = [hex, format!("{rc},{gc},{bc}"), format!("hsl({h},{s}%,{l}%)")];
            let cw = ((inner.w - 28.0) / 3.0).max(40.0);
            for (i, txt) in chips.iter().enumerate() {
                let cr = RectF { x: inner.x + 22.0 + i as f32 * (cw + 3.0), y: cy, w: cw, h: 20.0 };
                p.round_rect(cr, 7.0, faint(theme.text, 0x16));
                p.light_as(cr, 7.0);
                p.text(txt, cr, &TextStyle { size: 11.0, mono: true, ..chip });
                hits.push(HitRegion { rect: cr, action: Action::Dev(DevAction::CopyColorFmt(i as u8)), drag: false });
            }
            cy += 24.0;
        }

        p.text(tr("GitHub CI"), RectF { x: inner.x, y: cy, w: inner.w - 58.0, h: 18.0 }, &text_style(11.0, 600, theme.subtext));
        let cr = RectF { x: inner.x + inner.w - 54.0, y: cy, w: 54.0, h: 20.0 };
        p.round_rect(cr, 7.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(cr, 7.0);
        p.text(tr("Check"), cr, &chip);
        hits.push(HitRegion { rect: cr, action: Action::Dev(DevAction::RefreshCi), drag: false });
        cy += 22.0;

        if self.ci.runs.is_empty() {
            let msg = self.ci.error.as_deref().unwrap_or(if self.ci_busy { tr("Checking workflows…") } else { tr("Add [dev].repos = [\"owner/repo\"] in config") });
            p.text(msg, RectF { x: inner.x, y: cy, w: inner.w, h: 18.0 }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, if self.ci.error.is_some() { C_ERR } else { theme.subtext }) });
        } else {
            let avail_bot = if self.status.is_some() { inner.y + inner.h - 18.0 } else { inner.y + inner.h };
            for run in self.ci.runs.iter().take(2) {
                if cy + 20.0 > avail_bot { break; }
                let rr = RectF { x: inner.x, y: cy, w: inner.w, h: 20.0 };
                let c = if run.is_building() { C_WARN } else if run.conclusion == "success" { C_OK } else { C_ERR };
                p.light_as(rr, 6.0);
                p.text(&run.summary(), rr, &TextStyle { ellipsis: true, ..text_style(10.5, 600, c) });
                if !run.html_url.is_empty() {
                    hits.push(HitRegion { rect: rr, action: Action::Dev(DevAction::OpenCiRun(run.html_url.clone())), drag: false });
                }
                cy += 21.0;
            }
        }
        if let Some(st) = &self.status {
            p.text(st, RectF { x: inner.x, y: inner.y + inner.h - 16.0, w: inner.w, h: 16.0 }, &TextStyle { ellipsis: true, ..text_style(11.0, 600, C_OK) });
        }
    }
}

impl Panel for DevPanel {
    fn id(&self) -> PanelId { PanelId::Dev }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.status = None;
        self.poll_ports(ctx.tx);
        self.poll_ci(&ctx.cfg.dev.repos, &ctx.cfg.dev.github_token, ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        if area.w >= 430.0 {
            let w = (area.w - GAP) / 2.0;
            self.draw_ports(p, RectF { w, ..area }, &theme, hits);
            self.draw_tools_and_ci(p, RectF { x: area.x + w + GAP, w, ..area }, &theme, hits);
        } else {
            let h1 = 144.0;
            self.draw_ports(p, RectF { h: h1, ..area }, &theme, hits);
            self.draw_tools_and_ci(p, RectF { y: area.y + h1 + GAP, h: (area.h - h1 - GAP).max(150.0), ..area }, &theme, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Dev(act) = a else { return false };
        match act {
            DevAction::RefreshPorts => self.poll_ports(ctx.tx),
            DevAction::OpenPort(p) => open_localhost(*p),
            DevAction::KillPort(pid) => {
                let armed = self.armed_kill.is_some_and(|(id, t)| id == *pid && t.elapsed().as_secs() < 3);
                if armed {
                    self.armed_kill = None;
                    match kill_pid(*pid) {
                        Ok(()) => { self.status = Some(trf("Stopped PID {}", &[pid])); self.poll_ports(ctx.tx); }
                        Err(e) => self.status = Some(e),
                    }
                } else {
                    self.armed_kill = Some((*pid, Instant::now()));
                }
            }
            DevAction::PickColor => eyedropper::open(ctx.tx.clone()),
            DevAction::CopyColorFmt(kind) => {
                if let Some((r, g, b)) = self.picked {
                    let (h, s, l) = rgb_to_hsl(r, g, b);
                    let txt = match kind { 0 => format!("#{r:02X}{g:02X}{b:02X}"), 1 => format!("rgb({r}, {g}, {b})"), _ => format!("hsl({h}, {s}%, {l}%)") };
                    let _ = clip_write(ctx.hwnd, Payload::Text(&txt));
                    self.status = Some(trf("Copied {}", &[&txt]));
                }
            }
            DevAction::GenUuid => {
                let u = uuid_v4();
                let _ = clip_write(ctx.hwnd, Payload::Text(&u));
                self.status = Some(trf("Copied {}", &[&&u[..8]]));
            }
            DevAction::CopyEpoch => {
                let raw = read_text(ctx.hwnd).unwrap_or_default();
                if let Some((loc, _)) = format_timestamp(&raw) {
                    let _ = clip_write(ctx.hwnd, Payload::Text(&loc));
                    self.status = Some(loc);
                } else {
                    let ep = now_unix_secs().to_string();
                    let _ = clip_write(ctx.hwnd, Payload::Text(&ep));
                    self.status = Some(trf("Copied {}", &[&ep]));
                }
            }
            DevAction::PrettyJson => {
                let raw = read_text(ctx.hwnd).unwrap_or_default();
                match pretty_json(&raw) {
                    Ok(pretty) => { let _ = clip_write(ctx.hwnd, Payload::Text(&pretty)); self.status = Some(tr("Formatted JSON copied").into()); }
                    Err(e) => self.status = Some(e),
                }
            }
            DevAction::ToggleBase64 => {
                let raw = read_text(ctx.hwnd).unwrap_or_default();
                let out = base64_decode_text(&raw).filter(|s| !s.is_empty()).unwrap_or_else(|| base64_encode(raw.as_bytes()));
                if !raw.is_empty() {
                    let _ = clip_write(ctx.hwnd, Payload::Text(&out));
                    self.status = Some(tr("Base64 copied").into());
                }
            }
            DevAction::RefreshCi => { self.ci_busy = false; self.poll_ci(&ctx.cfg.dev.repos, &ctx.cfg.dev.github_token, ctx.tx); }
            DevAction::OpenCiRun(u) => github_ci::open_url(u),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::DevPorts(list) => { self.ports_busy = false; self.ports = list.clone(); true }
            AppEvent::GitHubCi(snap) => { self.ci_busy = false; self.ci = snap.clone(); true }
            AppEvent::PickedColor(r, g, b) => { self.picked = Some((*r, *g, *b)); self.status = Some(format!("#{r:02X}{g:02X}{b:02X} copied")); true }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> { Some(2500) }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        if let Some(pt) = self.ports.iter().find(|p| p.is_dev).or(self.ports.first()) {
            return Some(WheelSummary {
                value: format!(":{}", pt.port),
                detail: format!("{} · {}", self.ports.len(), pt.process.trim_end_matches(".exe")),
                accent: C_OK,
            });
        }
        let (sum, building) = self.ci_summary()?;
        Some(WheelSummary {
            value: if building { "CI…" } else { "CI" }.into(),
            detail: sum,
            accent: if building { C_WARN } else { C_OK },
        })
    }
}
