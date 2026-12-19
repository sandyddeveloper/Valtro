//! Queued multi-file transfer tracking, throughput calculation, and cancellation.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::protocol::{RemoteEntry, WireMsg};
use super::transfer::{self, pull_file_with_progress, push_file_with_progress};
use super::transport::ActiveSession;
use super::PhoneNews;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;

fn entry_cache() -> &'static Mutex<Vec<RemoteEntry>> {
    static CACHE: OnceLock<Mutex<Vec<RemoteEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn set_cached_entries(entries: Vec<RemoteEntry>) {
    if let Ok(mut g) = entry_cache().lock() {
        *g = entries;
    }
}

pub fn cached_entries() -> Vec<RemoteEntry> {
    entry_cache().lock().map(|g| g.clone()).unwrap_or_default()
}

/// Shared progress snapshot rendered by Phone and Shelf panels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferView {
    pub name: String,
    pub done: u64,
    pub total: u64,
    pub sending: bool,
    pub bps: u64,
    pub index: usize,
    pub count: usize,
}

pub fn format_bps(bps: u64) -> String {
    if bps == 0 {
        return String::new();
    }
    if bps >= 1024 * 1024 {
        format!("{:.1} MB/s", bps as f64 / (1024.0 * 1024.0))
    } else if bps >= 1024 {
        format!("{} KB/s", bps / 1024)
    } else {
        format!("{bps} B/s")
    }
}

pub fn cancel_transfer() {
    transfer::request_cancel();
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_progress(
    tx: &EventSender,
    last: &mut Instant,
    started: Instant,
    sending: bool,
    n: &str,
    d: u64,
    t: u64,
    index: usize,
    count: usize,
) {
    if d == 0 || d == t || last.elapsed() >= Duration::from_millis(45) {
        *last = Instant::now();
        let ms = started.elapsed().as_millis().max(1) as u64;
        let bps = d.saturating_mul(1000) / ms;
        tx.send(AppEvent::Phone(PhoneNews::TransferProgress {
            name: n.to_string(),
            done: d,
            total: t,
            sending,
            bps,
            index,
            count,
        }));
    }
}

pub(super) fn run_send_queue(session: ActiveSession, secret: [u8; 32], paths: Vec<PathBuf>, auto_open: bool, tx: EventSender) {
    transfer::reset_cancel();
    crate::net::spawn("phone-push-files", move || {
        let mut ok_count = 0usize;
        let mut first_err = None;
        let total_files = paths.len();
        for (idx, p) in paths.iter().enumerate() {
            if transfer::is_cancelled() {
                tx.send(AppEvent::Phone(PhoneNews::TransferTrouble(tr("Transfer cancelled").into())));
                return;
            }
            let started = Instant::now();
            let mut last = started;
            let res = push_file_with_progress(&session.ip, session.file_port, &session.device.id, &secret, p, auto_open, |n, d, t| {
                emit_progress(&tx, &mut last, started, true, n, d, t, idx + 1, total_files);
            });
            match res {
                Ok(name) => {
                    ok_count += 1;
                    let size = std::fs::metadata(p).map_or(0, |m| m.len());
                    if let Ok(mut ws) = session.writer.lock() {
                        let _ = super::transport::write_encrypted(
                            &mut ws,
                            &session.secret,
                            &WireMsg::FileOffer {
                                name: name.clone(),
                                size,
                                sha256_hex: String::new(),
                                token: transfer::token_for(&secret, "push", &name, size),
                                auto_open,
                            },
                        );
                    }
                }
                Err(e) if transfer::is_cancelled() || e.contains("cancel") => {
                    tx.send(AppEvent::Phone(PhoneNews::TransferTrouble(tr("Transfer cancelled").into())));
                    return;
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        tx.send(AppEvent::Phone(PhoneNews::FileSent { count: ok_count, trouble: first_err }));
    });
}

pub(super) fn run_pull_queue(
    session: ActiveSession,
    secret: [u8; 32],
    items: Vec<(String, String, u64)>,
    open_after: bool,
    download_dir: String,
    tx: EventSender,
) {
    transfer::reset_cancel();
    crate::net::spawn("phone-pull-files", move || {
        let dest_root = transfer::downloads_dir(&download_dir);
        let total_files = items.len();
        for (idx, (remote_id, name, size)) in items.into_iter().enumerate() {
            if transfer::is_cancelled() {
                tx.send(AppEvent::Phone(PhoneNews::TransferTrouble(tr("Transfer cancelled").into())));
                return;
            }
            let started = Instant::now();
            let mut last = started;
            let res = pull_file_with_progress(
                &session.ip,
                session.file_port,
                &session.device.id,
                &secret,
                &remote_id,
                &name,
                size,
                &dest_root,
                |n, d, t| emit_progress(&tx, &mut last, started, false, n, d, t, idx + 1, total_files),
            );
            match res {
                Ok(local) => tx.send(AppEvent::Phone(PhoneNews::FileReceived {
                    path: local,
                    name,
                    auto_open: open_after && total_files == 1,
                })),
                Err(e) => {
                    tx.send(AppEvent::Phone(PhoneNews::TransferTrouble(e)));
                    return;
                }
            }
        }
    });
}
