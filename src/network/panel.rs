//! Responsive Network Speed, ICMP/TCP Ping, Local/Public IP ("findmyip"),
//! and quick DNS Flush / Wi-Fi Reconnect panel (renders in Top Island or Sidebar).

use std::net::Ipv4Addr;
use std::time::Instant;

use super::ping::{PingProto, PingResult, measure_ping};
use super::sys::{
    LocalIpInfo, PublicIpInfo, active_adapters, cached_public_ip, fetch_public_ip,
    flush_dns_cache, format_bps, format_link, local_ip_info, reconnect_wifi, store_public_ip, wifi_signal,
};
use crate::clipboard::watch::{Payload, write as clip_write};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::vitals::Ring;
use crate::widgets::panel::{BUTTON_ALPHA, GAP, draw_tile_surface, faint, text_style};

const C_DOWN: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_UP: Rgba = Rgba(0xA7, 0x8B, 0xFA, 0xFF);
const C_OK: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);
const C_WARN: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum NetAction {
    CopyLocalIp,
    CopyPublicIp,
    TogglePingTarget,
    RefreshAll,
    FlushDns,
    ReconnectWifi,
}

#[derive(Clone, Debug, Default)]
pub struct NetSnapshot {
    pub adapter: String,
    pub wifi: Option<(String, u8, i32, u32)>,
    pub link_bps: u64,
    pub down_bps: u64,
    pub up_bps: u64,
    pub local: LocalIpInfo,
    pub public: Option<PublicIpInfo>,
    pub ping: Option<PingResult>,
}

pub struct NetworkPanel {
    snap: NetSnapshot,
    down_hist: Ring,
    up_hist: Ring,
    prev_octets: Option<(String, u64, u64, Instant)>,
    ping_target: Ipv4Addr,
    note: Option<String>,
    last_sample: Option<Instant>,
    pub_fetching: bool,
    ping_busy: bool,
}

impl Default for NetworkPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkPanel {
    pub fn new() -> Self {
        Self {
            snap: NetSnapshot { public: cached_public_ip(), local: local_ip_info(), ..Default::default() },
            down_hist: Ring::default(),
            up_hist: Ring::default(),
            prev_octets: None,
            ping_target: Ipv4Addr::new(1, 1, 1, 1),
            note: None,
            last_sample: None,
            pub_fetching: false,
            ping_busy: false,
        }
    }

    fn refresh_fast(&mut self, tx: &crate::events::EventSender) {
        self.snap.local = local_ip_info();
        self.snap.wifi = wifi_signal();
        let adapters = active_adapters();
        let chosen = adapters.iter().find(|a| a.is_wifi && a.in_octets > 0).or_else(|| adapters.first());
        let now = Instant::now();
        if let Some(ad) = chosen {
            self.snap.adapter = ad.alias.clone();
            self.snap.link_bps = ad.link_bps;
            if let Some((ref old_name, old_in, old_out, old_t)) = self.prev_octets && old_name == &ad.alias {
                let dt = now.duration_since(old_t).as_secs_f64();
                if dt >= 0.4 {
                    let down = ((ad.in_octets.saturating_sub(old_in) as f64 * 8.0) / dt) as u64;
                    let up = ((ad.out_octets.saturating_sub(old_out) as f64 * 8.0) / dt) as u64;
                    (self.snap.down_bps, self.snap.up_bps) = (down, up);
                    self.down_hist.push((down as f32 / 1_000_000.0).min(500.0));
                    self.up_hist.push((up as f32 / 1_000_000.0).min(500.0));
                    self.prev_octets = Some((ad.alias.clone(), ad.in_octets, ad.out_octets, now));
                }
            } else { self.prev_octets = Some((ad.alias.clone(), ad.in_octets, ad.out_octets, now)); }
        }
        if !self.ping_busy {
            self.ping_busy = true;
            let (host, tx2) = (self.ping_target, tx.clone());
            crate::net::spawn("net-ping", move || tx2.send(AppEvent::NetPing(measure_ping(host, 900))));
        }
        self.last_sample = Some(now);
    }

    fn refresh_public(&mut self, tx: &crate::events::EventSender) {
        if self.pub_fetching { return; }
        self.pub_fetching = true;
        let tx2 = tx.clone();
        crate::net::spawn("public-ip", move || {
            let res = fetch_public_ip();
            if let Some(ref v) = res { store_public_ip(v.clone()); }
            tx2.send(AppEvent::PublicIp(res));
        });
    }

    fn draw_throughput(&self, p: &mut Painter, r: RectF, theme: &crate::config::Theme) {
        let inner = draw_tile_surface(p, r);
        let head = if let Some((ref ssid, q, rssi, _)) = self.snap.wifi {
            format!("{ssid} · {rssi} dBm ({q}%)")
        } else if !self.snap.adapter.is_empty() {
            format!("{} · {}", self.snap.adapter, format_link(self.snap.link_bps))
        } else {
            tr("Disconnected").into()
        };
        p.text(tr("Network Speed"), RectF { h: 17.0, ..inner }, &text_style(12.5, 600, theme.text));
        p.text(&head, RectF { y: inner.y + 18.0, h: 15.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
        let half = inner.w / 2.0;
        let d_txt = format!("↓ {}", format_bps(self.snap.down_bps));
        let u_txt = format!("↑ {}", format_bps(self.snap.up_bps));
        p.text(&d_txt, RectF { x: inner.x, y: inner.y + 34.0, w: half, h: 18.0 }, &TextStyle { size: 12.0, weight: 700, color: C_DOWN, mono: true, ..TextStyle::default() });
        p.text(&u_txt, RectF { x: inner.x + half, y: inner.y + 34.0, w: half, h: 18.0 }, &TextStyle { size: 12.0, weight: 700, color: C_UP, mono: true, align: Align::Right, ..TextStyle::default() });
        let spark_y = inner.y + 56.0;
        let spark = RectF { x: inner.x, y: spark_y, w: inner.w, h: (inner.y + inner.h - spark_y).max(24.0) };
        p.area_chart(&self.down_hist.points(20.0), crate::vitals::VITALS_HISTORY, spark, C_DOWN);
        p.area_chart(&self.up_hist.points(20.0), crate::vitals::VITALS_HISTORY, spark, C_UP);
    }

    fn draw_ip_ping(&self, p: &mut Painter, r: RectF, theme: &crate::config::Theme, hits: &mut Vec<HitRegion>) {
        let inner = draw_tile_surface(p, r);
        let chip_st = TextStyle { align: Align::Center, ..text_style(11.0, 600, theme.text) };
        let mono = TextStyle { size: 11.5, weight: 600, color: theme.text, mono: true, ellipsis: true, ..TextStyle::default() };

        // Row 1: Local IP
        let row1 = RectF { h: 28.0, ..inner };
        p.round_rect(row1, 9.0, faint(theme.text, 0x0C));
        let l_ip = self.snap.local.ipv4.as_deref().unwrap_or(tr("Offline"));
        p.text(tr("Local IP"), RectF { x: row1.x + 8.0, y: row1.y, w: 62.0, h: row1.h }, &text_style(11.0, 500, theme.subtext));
        p.text(l_ip, RectF { x: row1.x + 68.0, y: row1.y, w: (row1.w - 122.0).max(40.0), h: row1.h }, &TextStyle { align: Align::Right, ..mono });
        let c1 = RectF { x: row1.x + row1.w - 48.0, y: row1.y + 4.0, w: 44.0, h: 20.0 };
        p.round_rect(c1, 7.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(c1, 7.0);
        p.text(tr("Copy"), c1, &chip_st);
        hits.push(HitRegion { rect: c1, action: Action::Net(NetAction::CopyLocalIp), drag: false });

        // Row 2: Public IP
        let row2 = RectF { y: row1.y + 32.0, h: 30.0, ..inner };
        p.round_rect(row2, 9.0, faint(theme.text, 0x0C));
        let pub_s = self.snap.public.as_ref().map(|v| v.ip.as_str()).unwrap_or(if self.pub_fetching { tr("Loading…") } else { tr("Offline") });
        let isp = self.snap.public.as_ref().map(|v| v.isp_location.as_str()).unwrap_or("");
        p.text(tr("Public IP"), RectF { x: row2.x + 8.0, y: row2.y + 1.0, w: 80.0, h: 15.0 }, &text_style(11.0, 500, theme.subtext));
        if !isp.is_empty() {
            p.text(isp, RectF { x: row2.x + 8.0, y: row2.y + 15.0, w: (row2.w * 0.45).max(60.0), h: 14.0 }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
        }
        p.text(pub_s, RectF { x: row2.x + 74.0, y: row2.y, w: (row2.w - 128.0).max(40.0), h: row2.h }, &TextStyle { align: Align::Right, ..mono });
        let c2 = RectF { x: row2.x + row2.w - 48.0, y: row2.y + 5.0, w: 44.0, h: 20.0 };
        p.round_rect(c2, 7.0, faint(theme.text, BUTTON_ALPHA));
        p.light_as(c2, 7.0);
        p.text(tr("Copy"), c2, &chip_st);
        hits.push(HitRegion { rect: c2, action: Action::Net(NetAction::CopyPublicIp), drag: false });

        // Row 3: Ping pill + optional transient notice
        let row3 = RectF { y: row2.y + 35.0, h: 22.0, ..inner };
        let (p_txt, p_col) = match &self.snap.ping {
            Some(pr) => match pr.ms {
                Some(ms) => {
                    let proto = if pr.proto == PingProto::Tcp { " TCP" } else { "" };
                    let c = if ms < 60 { C_OK } else if ms < 140 { C_WARN } else { Rgba(0xFF, 0x55, 0x55, 0xFF) };
                    (format!("Ping {}: {} ms{proto}", pr.host, ms), c)
                }
                None => (format!("Ping {}: timeout", pr.host), C_WARN),
            },
            None => (format!("Ping {}…", self.ping_target), theme.subtext),
        };
        let p_pill = RectF { w: if self.note.is_some() { row3.w * 0.56 } else { row3.w }, ..row3 };
        p.round_rect(p_pill, 8.0, faint(theme.text, 0x0C));
        p.light_as(p_pill, 8.0);
        p.text(&p_txt, RectF { x: p_pill.x + 8.0, w: p_pill.w - 16.0, ..p_pill }, &TextStyle { size: 11.0, weight: 600, color: p_col, mono: true, ellipsis: true, ..TextStyle::default() });
        hits.push(HitRegion { rect: p_pill, action: Action::Net(NetAction::TogglePingTarget), drag: false });
        if let Some(msg) = &self.note {
            p.text(msg, RectF { x: p_pill.x + p_pill.w + 6.0, y: row3.y, w: row3.w - p_pill.w - 6.0, h: row3.h }, &TextStyle { size: 11.0, weight: 600, color: C_OK, align: Align::Right, ellipsis: true, ..TextStyle::default() });
        }

        // Row 4: Bottom action buttons
        let by = inner.y + inner.h - 24.0;
        let bw = ((inner.w - 12.0) / 3.0).max(52.0);
        let btns = [(tr("Flush DNS"), NetAction::FlushDns), (tr("Wi-Fi"), NetAction::ReconnectWifi), (tr("Refresh"), NetAction::RefreshAll)];
        for (i, (label, act)) in btns.into_iter().enumerate() {
            let br = RectF { x: inner.x + i as f32 * (bw + 6.0), y: by, w: bw, h: 24.0 };
            p.round_rect(br, 8.0, faint(theme.text, BUTTON_ALPHA));
            p.light_as(br, 8.0);
            p.text(label, br, &chip_st);
            hits.push(HitRegion { rect: br, action: Action::Net(act), drag: false });
        }
    }
}

impl Panel for NetworkPanel {
    fn id(&self) -> PanelId { PanelId::Network }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.note = None;
        self.refresh_fast(ctx.tx);
        self.refresh_public(ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.ping_busy = false;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        if area.w >= 430.0 {
            let w = (area.w - GAP) / 2.0;
            self.draw_throughput(p, RectF { w, ..area }, &theme);
            self.draw_ip_ping(p, RectF { x: area.x + w + GAP, w, ..area }, &theme, hits);
        } else {
            let h1 = 116.0;
            self.draw_throughput(p, RectF { h: h1, ..area }, &theme);
            self.draw_ip_ping(p, RectF { y: area.y + h1 + GAP, h: (area.h - h1 - GAP).max(154.0), ..area }, &theme, hits);
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Net(act) = a else { return false };
        match act {
            NetAction::CopyLocalIp => {
                if let Some(ip) = &self.snap.local.ipv4 {
                    let _ = clip_write(ctx.hwnd, Payload::Text(ip));
                    self.note = Some(trf("Copied {}", &[ip]));
                }
            }
            NetAction::CopyPublicIp => {
                if let Some(pub_ip) = &self.snap.public {
                    let _ = clip_write(ctx.hwnd, Payload::Text(&pub_ip.ip));
                    self.note = Some(trf("Copied {}", &[&pub_ip.ip]));
                }
            }
            NetAction::TogglePingTarget => {
                self.ping_target = if self.ping_target == Ipv4Addr::new(1, 1, 1, 1) { Ipv4Addr::new(8, 8, 8, 8) } else { Ipv4Addr::new(1, 1, 1, 1) };
                self.refresh_fast(ctx.tx);
            }
            NetAction::RefreshAll => {
                self.pub_fetching = false;
                self.refresh_fast(ctx.tx);
                self.refresh_public(ctx.tx);
                self.note = None;
            }
            NetAction::FlushDns => {
                self.note = Some(if flush_dns_cache() { tr("DNS cache flushed").into() } else { tr("DNS flush failed").into() });
            }
            NetAction::ReconnectWifi => {
                let tx = ctx.tx.clone();
                crate::net::spawn("wifi-reconn", move || {
                    let msg = match reconnect_wifi() { Ok(()) => tr("Wi-Fi reconnected").into(), Err(e) => e };
                    tx.send(AppEvent::NetNotice(msg));
                });
                self.note = Some(tr("Reconnecting…").into());
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::NetPing(r) => { self.ping_busy = false; self.snap.ping = Some(r.clone()); true }
            AppEvent::PublicIp(v) => { self.pub_fetching = false; if v.is_some() { self.snap.public = v.clone(); } true }
            AppEvent::NetNotice(m) => { self.note = Some(m.clone()); true }
            AppEvent::ConfigChanged if self.last_sample.is_some_and(|t| t.elapsed().as_secs() >= 1) => { self.refresh_fast(ctx.tx); true }
            _ => false,
        }
    }

    fn tick_ms(&self) -> Option<u32> { Some(1200) }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        let ping = self.snap.ping.as_ref().and_then(|p| p.ms).map(|ms| format!("{ms}ms"));
        let value = format!("↓{}", format_bps(self.snap.down_bps));
        let detail = ping.map_or_else(|| self.snap.local.ipv4.clone().unwrap_or_else(|| self.snap.adapter.clone()), |ms| format!("↑{} · {ms}", format_bps(self.snap.up_bps)));
        Some(WheelSummary { value, detail, accent: C_DOWN })
    }
}
