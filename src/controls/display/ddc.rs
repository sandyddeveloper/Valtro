//! DDC/CI external monitor probing, handle caching, and persistent failure skipping.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR,
    SetMonitorBrightness,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::core::{BOOL, PCWSTR};

/// One external monitor that speaks DDC/CI, with the range it reported.
pub(super) struct Ddc {
    monitor: PHYSICAL_MONITOR,
    min: u32,
    max: u32,
}

impl Ddc {
    pub(super) fn get(&self) -> Option<f32> {
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        let ok = unsafe { GetMonitorBrightness(self.monitor.hPhysicalMonitor, &mut min, &mut cur, &mut max) } != 0;
        (ok && max > min).then(|| (cur.clamp(min, max) - min) as f32 / (max - min) as f32)
    }

    pub(super) fn set(&self, v: f32) -> bool {
        let target = self.min + ((self.max - self.min) as f32 * v.clamp(0.0, 1.0)).round() as u32;
        unsafe { SetMonitorBrightness(self.monitor.hPhysicalMonitor, target) != 0 }
    }
}

impl Drop for Ddc {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitors(&[self.monitor]);
        }
    }
}

fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let list = unsafe { &mut *(out.0 as *mut Vec<HMONITOR>) };
        list.push(h);
        BOOL(1)
    }
    let mut mons: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut mons as *mut _ as isize));
    }
    mons
}

/// A connected monitor's identity: handle plus PnP device ID (read from GDI,
/// without touching DDC/CI) so a swapped monitor is still probed afresh even
/// if Windows reuses the handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MonitorKey {
    pub(super) handle: isize,
    pub(super) device: String,
}

fn monitor_device_id(h: HMONITOR) -> String {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(h, &mut mi as *mut _ as *mut _).as_bool() {
            return String::new();
        }
        let mut dev = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !EnumDisplayDevicesW(PCWSTR(mi.szDevice.as_ptr()), 0, &mut dev, 0).as_bool() {
            return String::new();
        }
        let len = dev.DeviceID.iter().position(|&c| c == 0).unwrap_or(dev.DeviceID.len());
        String::from_utf16_lossy(&dev.DeviceID[..len])
    }
}

pub(super) fn connected_monitors() -> Vec<(HMONITOR, MonitorKey)> {
    monitors()
        .into_iter()
        .map(|h| (h, MonitorKey { handle: h.0 as isize, device: monitor_device_id(h) }))
        .collect()
}

/// Remembers which monitors answered DDC/CI and which failed, across
/// `Display` instances (Quick Controls drops its service on close). A monitor
/// that never supported DDC/CI is skipped while it stays connected: active
/// adapters such as DP-to-VGA blank the screen on every failed
/// `GetMonitorBrightness` query (#85).
pub(super) struct DdcMemory<K> {
    worked: Vec<K>,
    failed: Vec<K>,
}

impl<K> DdcMemory<K> {
    pub(super) const fn new() -> DdcMemory<K> {
        DdcMemory { worked: Vec::new(), failed: Vec::new() }
    }
}

impl<K: Clone + PartialEq> DdcMemory<K> {
    pub(super) fn probe<T>(&mut self, current: &[K], mut query: impl FnMut(&K) -> Vec<T>) -> Vec<T> {
        self.worked.retain(|k| current.contains(k));
        self.failed.retain(|k| current.contains(k));
        let mut out = Vec::new();
        for key in current {
            if self.failed.contains(key) {
                continue;
            }
            let found = query(key);
            if found.is_empty() {
                if !self.worked.contains(key) {
                    self.failed.push(key.clone());
                }
            } else {
                if !self.worked.contains(key) {
                    self.worked.push(key.clone());
                }
                out.extend(found);
            }
        }
        out
    }
}

#[derive(Default)]
pub(super) struct DdcFailures {
    pub(super) counts: BTreeMap<String, u8>,
    pub(super) seen: HashSet<String>,
}

pub(super) fn parse_ddc_failures(text: &str, version: &str) -> Option<BTreeMap<String, u8>> {
    let mut counts = BTreeMap::new();
    let mut lines = text.lines().peekable();
    // The first line is the app version; after an update every skipped monitor gets one more try.
    let retry = lines.next_if(|line| !line.contains('\t')) != Some(version);
    for line in lines {
        let (count, device) = line.split_once('\t')?;
        let count = match count {
            "1" => 1,
            "2" => 2,
            _ => return None,
        };
        let count = if retry { 1 } else { count };
        if device.is_empty() || device.contains(char::is_control) || counts.insert(device.to_owned(), count).is_some() {
            return None;
        }
    }
    Some(counts)
}

pub(super) fn should_skip_ddc(failures: &DdcFailures, device: &str) -> bool {
    // A second failure only changes what happens on the next start.
    failures.counts.get(device) == Some(&2) && !failures.seen.contains(device)
}

pub(super) fn remember_ddc_result(failures: &mut DdcFailures, device: &str, answered: bool) -> bool {
    if device.is_empty() {
        return false;
    }
    let first = failures.seen.insert(device.to_owned());
    if answered {
        return failures.counts.remove(device).is_some();
    }
    if first {
        let count = failures.counts.entry(device.to_owned()).or_default();
        *count = (*count + 1).min(2);
    }
    first
}

fn ddc_skip_path() -> std::path::PathBuf {
    crate::config::data_dir().join("ddc-skip.txt")
}

fn read_ddc_failures() -> DdcFailures {
    let counts = std::fs::read_to_string(ddc_skip_path())
        .ok()
        .and_then(|text| parse_ddc_failures(&text, env!("CARGO_PKG_VERSION")));
    DdcFailures { counts: counts.unwrap_or_default(), seen: HashSet::new() }
}

fn write_ddc_failures(failures: &DdcFailures) -> std::io::Result<()> {
    use std::fmt::Write;

    let path = ddc_skip_path();
    let tmp = path.with_extension("tmp");
    let mut text = String::new();
    let _ = writeln!(text, "{}", env!("CARGO_PKG_VERSION"));
    for (device, count) in &failures.counts {
        let _ = writeln!(text, "{count}\t{device}");
    }
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

static DDC_MEMORY: Mutex<Option<(DdcMemory<MonitorKey>, DdcFailures)>> = Mutex::new(None);

fn probe_ddc_monitor(h: HMONITOR) -> (Vec<Ddc>, Option<bool>) {
    let mut n = 0u32;
    if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n) }.is_err() || n == 0 {
        return (Vec::new(), None);
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
    if unsafe { GetPhysicalMonitorsFromHMONITOR(h, &mut list) }.is_err() {
        return (Vec::new(), None);
    }
    let mut out = Vec::new();
    let mut answered = false;
    for monitor in list {
        let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
        let ok = unsafe { GetMonitorBrightness(monitor.hPhysicalMonitor, &mut min, &mut cur, &mut max) } != 0;
        answered |= ok;
        if ok && max > min {
            out.push(Ddc { monitor, min, max });
        } else {
            unsafe {
                let _ = DestroyPhysicalMonitors(&[monitor]);
            }
        }
    }
    (out, Some(answered))
}

/// Every external monitor that answers a brightness question; the rest
/// (the built-in panel and monitors without DDC/CI) are let go at once and
/// remembered to avoid repeated queries, including across app starts.
pub(super) fn ddc_screens(connected: &[(HMONITOR, MonitorKey)]) -> Vec<Ddc> {
    let keys: Vec<MonitorKey> = connected.iter().map(|(_, k)| k.clone()).collect();
    let mut state = DDC_MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    let (mem, failures) = state.get_or_insert_with(|| (DdcMemory::new(), read_ddc_failures()));
    let mut changed = false;
    let found = mem.probe(&keys, |key| {
        if should_skip_ddc(failures, &key.device) {
            return Vec::new();
        }
        let (found, answered) = connected.iter().find(|(_, k)| k == key).map(|(h, _)| probe_ddc_monitor(*h)).unwrap_or_default();
        if let Some(answered) = answered {
            changed |= remember_ddc_result(failures, &key.device, answered);
        }
        found
    });
    if changed {
        let _ = write_ddc_failures(failures);
    }
    found
}
