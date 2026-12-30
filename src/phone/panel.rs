//! Interactive `Panel` controller for the Dynamic Island `Phone` tab (`PanelId::Phone`).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::bt_bridge::{BtPhoneStatus, open_local_file, status_for};
use super::protocol::{BrowseScope, CallActionCmd, CallPhase, DeviceCmd, MobileCall, MobileNotif, PhoneCaps, RemoteEntry, WireMsg};
use super::store::{PairSession, PairedDevice};
use super::{PhoneNews, TransferView, begin_pairing, connected_device, send_files, set_cached_entries};
use crate::config::{Rgba, data_dir};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::kept;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::shelf::Shelf;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PhoneView {
    #[default]
    Live,
    Files,
    Pair,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PhoneAction {
    View(PhoneView),
    OpenBrowserQr,
    Cmd(DeviceCmd),
    Call(CallActionCmd),
    PushShelf,
    StartReply(String),
    SendReply,
    DismissNotif(String),
    Browse(BrowseScope),
    OpenFolder { id: String, name: String },
    FolderUp,
    FocusFilter,
    ToggleSelect(String),
    SelectAllFiles,
    PullSelected,
    CancelTransfer,
    PullOpen { id: String, name: String, size: u64 },
    RefreshPair,
    CopyPairUri,
    ToggleQrMode,
    Unpair(String),
    BluetoothAudio,
}

#[derive(Default)]
pub struct PhonePanel {
    pub view: PhoneView,
    pub device: Option<PairedDevice>,
    pub caps: PhoneCaps,
    pub battery: Option<(u8, bool)>,
    pub wifi_name: String,
    pub bt: BtPhoneStatus,
    pub call: MobileCall,
    pub notifs: Vec<MobileNotif>,
    pub scope: BrowseScope,
    pub folder_stack: Vec<(Option<String>, String)>,
    pub current_folder: Option<String>,
    pub folder_label: String,
    pub filter: Field,
    pub selected: HashSet<String>,
    pub entries: Vec<RemoteEntry>,
    pub reply_to: Option<String>,
    pub input: Field,
    pub pair: Option<PairSession>,
    pub web_qr: bool,
    pub web_share: Option<(String, String, u16, Option<super::qr::QrMatrix>)>,
    pub transfer: Option<TransferView>,
    pub status: Option<String>,
    pub status_at: Option<Instant>,
    pub scroll: f32,
    pending_popups: Vec<PopupKind>,
}

impl PhonePanel {
    pub fn new() -> Self {
        let mut s = Self::default();
        s.device = connected_device();
        if let Some(d) = &s.device {
            s.caps = d.caps;
            s.bt = status_for(&d.name);
        }
        s
    }

    pub(super) fn set_status(&mut self, msg: String) {
        self.status = Some(msg);
        self.status_at = Some(Instant::now());
    }

    fn on_wire(&mut self, msg: &WireMsg, ctx: &mut Ctx) {
        match msg {
            WireMsg::Telemetry { battery, charging, wifi_name, .. } => {
                self.battery = Some((*battery, *charging));
                self.wifi_name = wifi_name.clone();
            }
            WireMsg::Notif(n) => {
                self.notifs.retain(|old| old.id != n.id);
                self.notifs.insert(0, n.clone());
                self.notifs.truncate(25);
                if ctx.cfg.phone.notifications && ctx.cfg.popups.phone {
                    self.pending_popups.push(PopupKind::MobileNotif { app: n.app.clone(), title: n.title.clone(), body: n.body.clone() });
                }
            }
            WireMsg::NotifRemoved { id } => self.notifs.retain(|n| n.id != *id),
            WireMsg::CallState(c) => {
                self.call = c.clone();
                if matches!(c.phase, CallPhase::Ringing | CallPhase::Active) && ctx.cfg.phone.call_popups && ctx.cfg.popups.phone {
                    self.pending_popups.push(PopupKind::MobileCall {
                        caller: c.caller.clone(),
                        number: c.number.clone(),
                        active: c.phase == CallPhase::Active,
                        hfp_ready: self.bt.connected && self.bt.hfp_audio,
                    });
                }
            }
            WireMsg::BrowseResp { scope, folder_id, path_label, entries } => {
                self.scope = *scope;
                self.current_folder = folder_id.clone();
                self.folder_label = path_label.clone();
                self.entries = entries.clone();
                set_cached_entries(entries.clone());
            }
            _ => {}
        }
    }

    pub(super) fn send_shelf(&mut self, ctx: &mut Ctx) {
        let shelf: Shelf = kept::load(&data_dir().join("shelf.json"));
        let paths: Vec<PathBuf> = shelf.items.into_iter().map(|i| PathBuf::from(i.path)).filter(|p| p.exists()).collect();
        if paths.is_empty() {
            self.status = Some(tr("No files on Shelf to send").into());
            return;
        }
        let n = paths.len();
        send_files(paths, ctx.cfg.phone.auto_open_files, ctx.tx.clone());
        self.status = Some(trf("Sending {} file(s) to phone…", &[&n]));
    }
}

impl Panel for PhonePanel {
    fn id(&self) -> PanelId {
        PanelId::Phone
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.device = connected_device();
        if let Some(d) = &self.device {
            self.caps = d.caps;
            self.bt = status_for(&d.name);
        } else if self.pair.is_none() {
            self.pair = begin_pairing();
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.status = None;
        self.status_at = None;
        self.input.release();
        self.filter.release();
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        if self.status_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(4)) {
            self.status = None;
            self.status_at = None;
        }
        super::render::draw_panel(p, area, self, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Phone(act) = a else { return false };
        super::actions::dispatch(self, act, ctx);
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let AppEvent::Phone(news) = e else { return false };
        match news {
            PhoneNews::Connected(dev) => {
                self.caps = dev.caps;
                self.bt = status_for(&dev.name);
                self.device = Some(dev.clone());
                self.pair = None;
                self.view = PhoneView::Live;
                self.status = Some(trf("Connected to {}", &[&dev.name]));
            }
            PhoneNews::Disconnected(id) if self.device.as_ref().is_some_and(|d| d.id == *id) => {
                self.device = None;
                self.call = MobileCall::default();
                self.transfer = None;
                self.status = Some(tr("Phone disconnected").into());
            }
            PhoneNews::Disconnected(_) => {}
            PhoneNews::TransferProgress { name, done, total, sending, bps, index, count } => {
                self.status_at = None;
                self.transfer = Some(TransferView { name: name.clone(), done: *done, total: *total, sending: *sending, bps: *bps, index: *index, count: *count });
            }
            PhoneNews::Wire(w) => self.on_wire(w, ctx),
            PhoneNews::FileReceived { path, name, auto_open } => {
                self.transfer = None;
                if ctx.cfg.popups.phone {
                    self.pending_popups.push(PopupKind::MobileFile { name: name.clone(), path: path.clone() });
                }
                if *auto_open {
                    open_local_file(path);
                }
                self.set_status(trf("Saved {}", &[name]));
            }
            PhoneNews::FileSent { count, trouble } => {
                self.transfer = None;
                self.set_status(trouble.clone().unwrap_or_else(|| trf("Sent {} file(s) to phone", &[count])));
            }
            PhoneNews::TransferTrouble(msg) => {
                self.transfer = None;
                self.set_status(msg.clone());
            }
        }
        true
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        if matches!(self.call.phase, CallPhase::Ringing | CallPhase::Active) {
            return Some(StripIndicator { glyph: '\u{E717}', color: Rgba(0x34, 0xD3, 0x99, 0xFF), badge: None });
        }
        if !self.notifs.is_empty() && self.device.is_some() {
            return Some(StripIndicator { glyph: '\u{E8EA}', color: Rgba(0x38, 0xBD, 0xF8, 0xFF), badge: Some(self.notifs.len().to_string()) });
        }
        if self.device.is_some() && let Some((pct, charging)) = self.battery {
            let col = if pct <= 20 && !charging { Rgba(0xFF, 0x59, 0x1A, 0xFF) } else { Rgba(0x34, 0xD3, 0x99, 0xFF) };
            return Some(StripIndicator { glyph: if charging { '\u{EBAB}' } else { '\u{E8EA}' }, color: col, badge: Some(format!("{pct}%")) });
        }
        None
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        super::actions::on_char(self, c)
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        super::actions::on_key(self, key)
    }

    fn holds_open(&self) -> bool {
        self.input.active() || self.filter.active()
    }

    fn tick_ms(&self) -> Option<u32> {
        self.status_at.map(|_| 500)
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        let next = (self.scroll - delta as f32 * 0.25).clamp(0.0, 900.0);
        (next - self.scroll).abs() > 0.5 && { self.scroll = next; true }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.pending_popups)
    }
}
