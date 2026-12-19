//! Same-Wi-Fi mobile connectivity service + Bluetooth HFP coordinator (`[phone]`).

pub mod actions;
pub mod bt_bridge;
pub mod crypto;
pub mod discovery;
pub mod panel;
pub mod protocol;
pub mod qr;
mod qr_ecc;
pub mod render;
pub mod store;
#[cfg(test)]
mod tests;
pub mod transfer;
pub mod transport;
pub mod web;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use protocol::{BrowseScope, CallActionCmd, DeviceCmd, WireMsg};
use store::{PairSession, PairedDevice, PhoneStore};
use transport::ActiveSession;

use crate::config::{Config, PhoneCfg, data_dir};
use crate::events::{AppEvent, EventSender};
use crate::log;

/// Background phone events delivered onto the UI message loop.
#[derive(Debug)]
pub enum PhoneNews {
    Connected(PairedDevice),
    Disconnected(String),
    Wire(WireMsg),
    TransferProgress { name: String, done: u64, total: u64, sending: bool },
    FileReceived { path: String, name: String, auto_open: bool },
    FileSent { count: usize, trouble: Option<String> },
    TransferTrouble(String),
}

struct Daemon {
    cfg: PhoneCfg,
    stop: Arc<AtomicBool>,
    ctrl_port: u16,
    file_port: u16,
    web_port: u16,
    web_token: String,
    store: Arc<Mutex<PhoneStore>>,
    store_path: PathBuf,
    pairing: Arc<Mutex<Option<PairSession>>>,
    active: Arc<Mutex<Option<ActiveSession>>>,
}

static DAEMON: OnceLock<Mutex<Option<Daemon>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<Daemon>> {
    DAEMON.get_or_init(|| Mutex::new(None))
}

/// Starts or updates the phone LAN daemon to match `cfg.phone`.
pub fn sync(cfg: &Config, tx: &EventSender) {
    let mut guard = slot().lock().unwrap();
    let want = cfg.phone.enabled;
    if !want {
        if let Some(d) = guard.take() {
            d.stop.store(true, Ordering::Relaxed);
        }
        return;
    }
    if let Some(d) = guard.as_mut() {
        if d.cfg.port == cfg.phone.port && d.cfg.transfer_port == cfg.phone.transfer_port {
            d.cfg = cfg.phone.clone();
            return;
        }
        d.stop.store(true, Ordering::Relaxed);
        *guard = None;
    }
    *guard = start_daemon(&cfg.phone, tx.clone()).inspect_err(|e| log::debug(&format!("phone daemon: {e}"))).ok();
}

pub fn shutdown() {
    if let Some(d) = slot().lock().unwrap().take() {
        d.stop.store(true, Ordering::Relaxed);
    }
}

fn start_daemon(cfg: &PhoneCfg, tx: EventSender) -> Result<Daemon, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let store_path = data_dir().join("phones.json");
    let store = Arc::new(Mutex::new(PhoneStore::load(&store_path)));
    let pairing = Arc::new(Mutex::new(None));
    let active = Arc::new(Mutex::new(None));

    let (ctrl_listener, ctrl_port) = transport::bind_control(cfg.port)?;
    let (file_listener, file_port) = transfer::bind_server(cfg.transfer_port)?;
    let (web_listener, web_port) = web::bind_server(cfg.transfer_port.saturating_add(1))?;
    let web_token = web::new_session_token();

    // Discovery UDP responder
    let (s_disc, st_disc, pr_disc) = (stop.clone(), store.clone(), pairing.clone());
    crate::net::spawn("phone-disc", move || {
        discovery::run_responder(s_disc, move || {
            let pc_id = st_disc.lock().map(|s| s.pc_id.clone()).unwrap_or_default();
            let pairing_on = pr_disc.lock().is_ok_and(|p| p.is_some());
            discovery::DiscoveryBeacon {
                proto: 1,
                pc_id,
                pc_name: discovery::pc_name(),
                ip: discovery::local_ipv4(),
                ctrl_port,
                file_port,
                pairing: pairing_on,
            }
        });
    });

    // Transfer HTTP/TCP file server
    let (s_xfer, st_xfer, tx_xfer) = (stop.clone(), store.clone(), tx.clone());
    let custom_dir = cfg.download_dir.clone();
    let auto_open = cfg.auto_open_files;
    crate::net::spawn("phone-xfer", move || {
        transfer::run_server(
            file_listener,
            s_xfer,
            move |id| st_xfer.lock().ok()?.get(id)?.secret(),
            move || transfer::downloads_dir(&custom_dir),
            move || auto_open,
            tx_xfer,
        );
    });

    // Control TCP accept loop
    let (s_ctrl, st_ctrl, sp_ctrl, pr_ctrl, act_ctrl) = (stop.clone(), store.clone(), store_path.clone(), pairing.clone(), active.clone());
    let tx_ctrl = tx.clone();
    crate::net::spawn("phone-ctrl", move || {
        transport::run_accept_loop(ctrl_listener, s_ctrl, file_port, st_ctrl, sp_ctrl, pr_ctrl, act_ctrl, tx_ctrl);
    });

    // Browser HTTP share server (for Google Lens / phone camera QR scanning)
    let (s_web, tok_web, dir_web) = (stop.clone(), web_token.clone(), cfg.download_dir.clone());
    let auto_web = cfg.auto_open_files;
    crate::net::spawn("phone-web", move || {
        web::run_server(web_listener, s_web, tok_web, move || transfer::downloads_dir(&dir_web), move || auto_web, tx);
    });

    Ok(Daemon { cfg: cfg.clone(), stop, ctrl_port, file_port, web_port, web_token, store, store_path, pairing, active })
}

/// Returns `(url, ip, port)` for zero-install browser file sharing on the same Wi-Fi.
pub fn web_share_url() -> Option<(String, String, u16)> {
    let guard = slot().lock().ok()?;
    let d = guard.as_ref()?;
    let ip = discovery::local_ipv4();
    let url = format!("http://{ip}:{}/?t={}", d.web_port, d.web_token);
    Some((url, ip, d.web_port))
}

/// Starts or refreshes an active QR pairing session and broadcasts a LAN announcement.
pub fn begin_pairing() -> Option<PairSession> {
    let guard = slot().lock().ok()?;
    let d = guard.as_ref()?;
    let pc_id = d.store.lock().ok()?.pc_id.clone();
    let pc_name = discovery::pc_name();
    let ip = discovery::local_ipv4();
    let ps = PairSession::create(pc_id.clone(), pc_name.clone(), ip.clone(), d.ctrl_port, d.file_port);
    *d.pairing.lock().ok()? = Some(ps.clone());
    discovery::broadcast_presence(&discovery::DiscoveryBeacon {
        proto: 1,
        pc_id,
        pc_name,
        ip,
        ctrl_port: d.ctrl_port,
        file_port: d.file_port,
        pairing: true,
    });
    Some(ps)
}

pub fn paired_devices() -> Vec<PairedDevice> {
    let guard = slot().lock().unwrap();
    if let Some(d) = guard.as_ref() {
        return d.store.lock().map(|s| s.devices.clone()).unwrap_or_default();
    }
    PhoneStore::load(&data_dir().join("phones.json")).devices
}

pub fn connected_device() -> Option<PairedDevice> {
    slot().lock().ok()?.as_ref()?.active.lock().ok()?.as_ref().map(|a| a.device.clone())
}

pub fn unpair(device_id: &str) {
    let guard = slot().lock().unwrap();
    if let Some(d) = guard.as_ref() {
        if let Ok(mut act) = d.active.lock()
            && act.as_ref().is_some_and(|a| a.device.id == device_id)
        {
            *act = None;
        }
        if let Ok(mut st) = d.store.lock()
            && st.remove(device_id)
        {
            st.save(&d.store_path);
        }
        return;
    }
    let path = data_dir().join("phones.json");
    let mut st = PhoneStore::load(&path);
    if st.remove(device_id) {
        st.save(&path);
    }
}

pub fn send_wire(msg: WireMsg) -> bool {
    let guard = slot().lock().unwrap();
    let Some(d) = guard.as_ref() else { return false };
    let Ok(act) = d.active.lock() else { return false };
    let Some(session) = act.as_ref() else { return false };
    let Ok(mut ws) = session.writer.lock() else { return false };
    transport::write_encrypted(&mut ws, &session.secret, &msg).is_ok()
}

pub fn send_cmd(cmd: DeviceCmd) -> bool { send_wire(WireMsg::RemoteCmd { cmd }) }
pub fn call_cmd(action: CallActionCmd, number: Option<String>) -> bool { send_wire(WireMsg::CallCmd { action, number }) }
pub fn dial(number: &str) -> bool { send_wire(WireMsg::Dial { number: number.trim().to_string() }) }
pub fn reply_notif(id: &str, text: &str) -> bool { send_wire(WireMsg::NotifReply { id: id.to_string(), text: text.to_string() }) }
pub fn dismiss_notif(id: &str) -> bool { send_wire(WireMsg::NotifDismiss { id: id.to_string() }) }
pub fn request_browse(scope: BrowseScope) -> bool { send_wire(WireMsg::BrowseReq { scope }) }
pub fn push_clipboard(text: &str) -> bool { send_wire(WireMsg::ClipboardPush { text: text.to_string() }) }
pub fn open_url(url: &str) -> bool { send_wire(WireMsg::OpenUrl { url: url.trim().to_string() }) }

fn active_session(tx: &EventSender) -> Option<(ActiveSession, [u8; 32])> {
    let snap = slot().lock().ok().and_then(|g| g.as_ref().and_then(|d| d.active.lock().ok()?.clone()));
    let Some(session) = snap else {
        tx.send(AppEvent::Phone(PhoneNews::TransferTrouble("No phone connected on Wi-Fi".into())));
        return None;
    };
    let secret = session.device.secret()?;
    Some((session, secret))
}

fn emit_progress(tx: &EventSender, last: &mut std::time::Instant, sending: bool, n: &str, d: u64, t: u64) {
    if d == 0 || d == t || last.elapsed() >= std::time::Duration::from_millis(45) {
        *last = std::time::Instant::now();
        tx.send(AppEvent::Phone(PhoneNews::TransferProgress { name: n.to_string(), done: d, total: t, sending }));
    }
}

/// Streams local files from PC (e.g., Shelf) to the currently connected phone.
pub fn send_files(paths: Vec<PathBuf>, auto_open: bool, tx: EventSender) {
    let Some((session, secret)) = active_session(&tx) else { return };
    crate::net::spawn("phone-push-files", move || {
        let mut ok_count = 0usize;
        let mut first_err = None;
        for p in paths {
            let mut last = std::time::Instant::now();
            let res = transfer::push_file_with_progress(&session.ip, session.file_port, &session.device.id, &secret, &p, auto_open, |n, d, t| {
                emit_progress(&tx, &mut last, true, n, d, t);
            });
            match res {
                Ok(name) => {
                    ok_count += 1;
                    let size = std::fs::metadata(&p).map_or(0, |m| m.len());
                    if let Ok(mut ws) = session.writer.lock() {
                        let _ = transport::write_encrypted(&mut ws, &session.secret, &WireMsg::FileOffer {
                            name: name.clone(), size, sha256_hex: String::new(),
                            token: transfer::token_for(&secret, "push", &name, size), auto_open,
                        });
                    }
                }
                Err(e) if first_err.is_none() => first_err = Some(e),
                Err(_) => {}
            }
        }
        tx.send(AppEvent::Phone(PhoneNews::FileSent { count: ok_count, trouble: first_err }));
    });
}

/// Pulls a remote file from the connected phone and emits `FileReceived` when ready.
pub fn pull_file(remote_id: String, name: String, size: u64, open_after: bool, download_dir: String, tx: EventSender) {
    let Some((session, secret)) = active_session(&tx) else { return };
    crate::net::spawn("phone-pull-file", move || {
        let dest_root = transfer::downloads_dir(&download_dir);
        let mut last = std::time::Instant::now();
        let res = transfer::pull_file_with_progress(&session.ip, session.file_port, &session.device.id, &secret, &remote_id, &name, size, &dest_root, |n, d, t| {
            emit_progress(&tx, &mut last, false, n, d, t);
        });
        match res {
            Ok(local) => tx.send(AppEvent::Phone(PhoneNews::FileReceived { path: local, name, auto_open: open_after })),
            Err(e) => tx.send(AppEvent::Phone(PhoneNews::TransferTrouble(e))),
        }
    });
}
