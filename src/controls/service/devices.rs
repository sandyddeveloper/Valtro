//! Background device state reader, async detail list fetcher, and state snapshot builder.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use super::{ControlsState, DetailKind, RESCAN_SECS, SLOW_MS, WIFI_RETRY_MS, WIFI_TRIES};
use crate::controls::access::{self, AccessState};
use crate::controls::audio::Audio;
use crate::controls::bluetooth::{self, BtDevice};
use crate::controls::display::Display;
use crate::controls::project::{self, ProjectMode};
use crate::controls::radios::{self, Radios};
use crate::controls::wifi::{LOCATION_OFF, Wifi, WifiNet};
use crate::controls::{network, nightlight, system};
use crate::log;
use crate::task_manager::sys::ProcReader;

/// How often a connected device's battery is asked again.
const BT_BATTERY_SECS: u64 = 60;

pub(super) struct Devices {
    pub(super) audio: Option<Audio>,
    pub(super) display: Display,
    pub(super) radios: Radios,
    pub(super) procs: ProcReader,
    pub(super) brightness: Option<f32>,
    pub(super) detail: Option<DetailKind>,
    pub(super) wifi: Option<Arc<Wifi>>,
    /// The list Windows was asked for.
    pub(super) asked: Option<(DetailKind, Receiver<List>)>,
    /// When it was asked.
    pub(super) asked_at: Option<Instant>,
    pub(super) last_scan: Option<Instant>,
    pub(super) networks: Vec<WifiNet>,
    pub(super) bt: Vec<BtDevice>,
    pub(super) access: AccessState,
    pub(super) project: Option<ProjectMode>,
    pub(super) cast: Vec<String>,
    pub(super) list_ready: bool,
    pub(super) list_slow: bool,
    /// Why the open page's list couldn't be read (e.g. location is off).
    pub(super) list_error: Option<String>,
    /// The connected device's battery as last found (its address, the
    /// battery), filled in by a thread of its own, and when it was asked.
    bt_battery: Arc<std::sync::Mutex<Option<(String, Option<u8>)>>>,
    bt_asked: Option<(String, Instant)>,
    /// A battery search is on its way: no second one on top of it.
    bt_busy: Arc<std::sync::atomic::AtomicBool>,
    /// Pages whose list Windows has given once: opened again, it shows at
    /// once while Windows is asked again (after Bluetooth is turned on that
    /// takes up to half a minute).
    pub(super) known: Vec<DetailKind>,
}

/// A battery search's answer: a search that found nothing keeps the last
/// good reading of the same device, rather than making it blink away.
pub(super) fn battery_after(last: Option<(String, Option<u8>)>, address: String, found: Option<u8>) -> Option<(String, Option<u8>)> {
    let kept = last.filter(|(a, _)| *a == address).and_then(|(_, p)| p);
    Some((address, found.or(kept)))
}

impl Devices {
    pub(super) fn new() -> Devices {
        let mut d = Devices {
            audio: Audio::new().ok(),
            display: Display::new(),
            radios: Radios::new(),
            procs: ProcReader::default(),
            brightness: None,
            detail: None,
            wifi: None,
            asked: None,
            asked_at: None,
            last_scan: None,
            networks: Vec::new(),
            bt: Vec::new(),
            access: AccessState::default(),
            project: None,
            cast: Vec::new(),
            list_ready: false,
            list_slow: false,
            list_error: None,
            bt_battery: Arc::new(std::sync::Mutex::new(None)),
            bt_asked: None,
            bt_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            known: Vec::new(),
        };
        d.brightness = d.display.brightness();
        d
    }

    /// The connected Bluetooth device and its battery when known. The
    /// battery is asked on another thread when the device changes, and
    /// again each minute.
    fn connected_device(&mut self) -> Option<(String, Option<u8>)> {
        let (address, name) = bluetooth::connected()?;
        let stale = self.bt_asked.as_ref().is_none_or(|(a, at)| *a != address || at.elapsed().as_secs() >= BT_BATTERY_SECS);
        if stale && !self.bt_busy.swap(true, std::sync::atomic::Ordering::AcqRel) {
            self.bt_asked = Some((address.clone(), Instant::now()));
            let (slot, busy, asked) = (self.bt_battery.clone(), self.bt_busy.clone(), address.clone());
            crate::net::spawn("controls-battery", move || {
                let pct = bluetooth::battery_of(&asked);
                if let Ok(mut s) = slot.lock() {
                    *s = battery_after(s.take(), asked, pct);
                }
                busy.store(false, std::sync::atomic::Ordering::Release);
            });
        }
        let battery = self.bt_battery.lock().ok().and_then(|s| s.as_ref().filter(|(a, _)| *a == address).and_then(|(_, p)| *p));
        Some((name, battery))
    }

    pub(super) fn wifi(&mut self) -> Option<&Arc<Wifi>> {
        if self.wifi.is_none() {
            self.wifi = Wifi::open().map(Arc::new);
        }
        self.wifi.as_ref()
    }

    /// Re-reads the open page; `force` rescans Wi-Fi now.
    pub(super) fn refresh_list(&mut self, force: bool) {
        match self.detail {
            Some(DetailKind::Accessibility) => self.access = access::read(&mut self.procs),
            Some(DetailKind::Project) => self.project = project::current(),
            Some(kind) => {
                if let Some(list) = self.ask(kind, force) {
                    self.take(list);
                    self.list_ready = true;
                }
                return;
            }
            None => return,
        }
        self.list_ready = true;
    }

    /// Asks Windows for a page's list on a thread of its own: that can take
    /// long, and for Wi-Fi Windows may first ask the user for permission. The
    /// switches don't wait for it. None: not there yet.
    fn ask(&mut self, kind: DetailKind, force: bool) -> Option<List> {
        if self.asked.as_ref().is_none_or(|(k, _)| *k != kind) {
            let job = self.reader(kind, force)?;
            let (tx, rx) = channel();
            log::debug(&format!("{kind:?} list asked"));
            crate::net::spawn("controls-list", move || {
                let at = Instant::now();
                let list = job();
                // A count only: the names are the user's.
                log::debug(&format!("{kind:?} list took {} ms, {} found", at.elapsed().as_millis(), list.len()));
                let _ = tx.send(list);
            });
            self.asked = Some((kind, rx));
            self.asked_at = Some(Instant::now());
        }
        let got = self.asked.as_ref()?.1.recv_timeout(Duration::from_millis(super::LIST_MS));
        if matches!(got, Err(RecvTimeoutError::Timeout)) {
            // Still waiting: an answer that comes late is still taken.
            self.list_slow = self.asked_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(SLOW_MS));
            return None;
        }
        self.asked = None;
        self.list_slow = false;
        got.ok()
    }

    fn reader(&mut self, kind: DetailKind, force: bool) -> Option<Box<dyn FnOnce() -> List + Send>> {
        match kind {
            DetailKind::Wifi => {
                let Some(w) = self.wifi().cloned() else { return Some(Box::new(|| List::Wifi(Ok(Vec::new())))) };
                let scan = force || self.last_scan.is_none_or(|t| t.elapsed().as_secs() >= RESCAN_SECS);
                if scan {
                    self.last_scan = Some(Instant::now());
                }
                Some(Box::new(move || {
                    if scan {
                        w.scan();
                    }
                    List::Wifi(read_again(|| w.networks(), WIFI_TRIES, Duration::from_millis(WIFI_RETRY_MS)))
                }))
            }
            DetailKind::Bluetooth => Some(Box::new(|| {
                #[cfg(test)]
                std::thread::sleep(Duration::from_millis(super::tests::SLOW_LIST_MS.load(std::sync::atomic::Ordering::Relaxed)));
                List::Bluetooth(bluetooth::devices())
            })),
            DetailKind::Cast => Some(Box::new(|| List::Cast(network::cast_targets()))),
            DetailKind::Accessibility | DetailKind::Project => None,
        }
    }

    fn take(&mut self, list: List) {
        let kind = list.kind();
        if !self.known.contains(&kind) {
            self.known.push(kind);
        }
        match list {
            List::Wifi(got) => {
                self.list_error = got.as_ref().err().cloned();
                self.networks = got.unwrap_or_default();
            }
            List::Bluetooth(l) => self.bt = l,
            List::Cast(l) => self.cast = l,
        }
    }
}

/// What a page shows, as Windows gave it.
pub(super) enum List {
    Wifi(Result<Vec<WifiNet>, String>),
    Bluetooth(Vec<BtDevice>),
    Cast(Vec<String>),
}

impl List {
    fn kind(&self) -> DetailKind {
        match self {
            List::Wifi(_) => DetailKind::Wifi,
            List::Bluetooth(_) => DetailKind::Bluetooth,
            List::Cast(_) => DetailKind::Cast,
        }
    }

    fn len(&self) -> usize {
        match self {
            List::Wifi(l) => l.as_ref().map_or(0, Vec::len),
            List::Bluetooth(l) => l.len(),
            List::Cast(l) => l.len(),
        }
    }
}

pub(super) fn read(d: &mut Devices, answered: u64, error: Option<String>) -> ControlsState {
    let (wifi, bluetooth) = d.radios.states();
    ControlsState {
        volume: d.audio.as_ref().and_then(|a| a.volume()),
        outputs: d.audio.as_ref().map(|a| a.list_outputs()).unwrap_or_default(),
        apps: d.audio.as_ref().map(|a| a.apps()).unwrap_or_default(),
        mic_muted: d.audio.as_ref().and_then(|a| a.mic_muted()),
        brightness: d.brightness,
        screen: d.display.chosen(),
        screens: d.display.screens().len(),
        wifi,
        wifi_name: wifi.filter(|on| *on).and_then(|_| network::wifi_name()),
        bluetooth,
        bt_connected: bluetooth.filter(|on| *on).and_then(|_| d.connected_device()),
        airplane: radios::airplane(),
        energy_saver: system::energy_saver(),
        live_captions: system::live_captions(&mut d.procs),
        night_light: nightlight::read(),
        hotspot: network::hotspot(),
        nearby: system::nearby(),
        battery: system::battery(),
        networks: d.networks.clone(),
        bt_devices: d.bt.clone(),
        access: d.access.clone(),
        project: d.project,
        cast_targets: d.cast.clone(),
        list_ready: d.list_ready,
        list_slow: d.list_slow,
        answered,
        error: error.or_else(|| list_error_shown(d.list_error.clone(), wifi)),
    }
}

/// Reads with `read` until it works, at most `tries` times `wait` apart:
/// just after Wi-Fi is turned on Windows can't list networks for a moment.
/// Location being off is no such moment.
pub(super) fn read_again<T>(mut read: impl FnMut() -> Result<T, String>, tries: u32, wait: Duration) -> Result<T, String> {
    let mut got = read();
    for _ in 1..tries {
        match &got {
            Err(e) if e != LOCATION_OFF => std::thread::sleep(wait),
            _ => break,
        }
        got = read();
    }
    got
}

/// The Wi-Fi list's error, unless Wi-Fi is off: then Windows can't list
/// networks, and the page already says the radio is off.
pub(super) fn list_error_shown(err: Option<String>, wifi: Option<bool>) -> Option<String> {
    err.filter(|_| wifi != Some(false))
}
