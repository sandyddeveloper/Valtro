//! Real-time camera & microphone active-app sensor monitor via Windows ConsentStore.

use std::collections::BTreeSet;
use std::path::Path;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ENUMERATE_SUB_KEYS, KEY_NOTIFY, KEY_QUERY_VALUE, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue,
    RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::audio::Audio;
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};

const CONSENT_WEBCAM: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
const CONSENT_MIC: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
const WAIT_POLL_MS: u32 = 1500;

/// Active camera/microphone usage and mute status across running desktop and Store apps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacySnapshot {
    pub cam_apps: Vec<String>,
    pub mic_apps: Vec<String>,
    pub mic_muted: bool,
}

impl PrivacySnapshot {
    pub fn cam_active(&self) -> bool {
        !self.cam_apps.is_empty()
    }

    pub fn mic_active(&self) -> bool {
        !self.mic_apps.is_empty()
    }

    pub fn any_active(&self) -> bool {
        self.cam_active() || self.mic_active()
    }

    pub fn active_app(&self) -> Option<&str> {
        self.cam_apps.first().or_else(|| self.mic_apps.first()).map(String::as_str)
    }

    pub fn summary(&self) -> Option<String> {
        let app = self.active_app()?;
        let kind = match (self.cam_active(), self.mic_active()) {
            (true, true) => tr("Cam & Mic"),
            (true, false) => tr("Cam"),
            (false, true) => tr("Mic"),
            (false, false) => return None,
        };
        Some(trf("{} · {}", &[&app, &kind]))
    }
}

/// True when a ConsentStore entry holds an open sensor session (`Start > 0 && (Stop == 0 || Start > Stop)`).
pub fn is_in_use(start: u64, stop: u64) -> bool {
    start > 0 && (stop == 0 || start > stop)
}

/// Formats packaged AUMID or `#`-delimited executable path into a short display name.
pub fn clean_app_name(subkey: &str) -> String {
    if subkey.contains('#') {
        let path = subkey.replace('#', r"\");
        let stem = Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or(subkey);
        return friendly_exe(stem);
    }
    let head = subkey.split('_').next().unwrap_or(subkey);
    let tail = head.rsplit('.').next().unwrap_or(head);
    friendly_exe(tail)
}

pub(super) fn friendly_exe(stem: &str) -> String {
    let low = stem.to_ascii_lowercase();
    match low.as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "firefox" => "Firefox".into(),
        "brave" => "Brave".into(),
        "obs64" | "obs32" | "obs" => "OBS".into(),
        "ms-teams" | "teams" | "msteams" => "Teams".into(),
        "zoom" => "Zoom".into(),
        "discord" | "discordptb" | "discordcanary" => "Discord".into(),
        "slack" => "Slack".into(),
        "windowscamera" => "Camera".into(),
        "soundrecorder" | "voicerecorder" => "Recorder".into(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => stem.into(),
            }
        }
    }
}

fn read_qword(key: HKEY, name: PCWSTR) -> u64 {
    let mut val = 0u64;
    let mut len = size_of::<u64>() as u32;
    let res = unsafe { RegGetValueW(key, None, name, RRF_RT_REG_QWORD, None, Some((&mut val as *mut u64).cast()), Some(&mut len)) };
    if res == ERROR_SUCCESS { val } else { 0 }
}

fn enum_subkeys(parent: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    let mut idx = 0u32;
    let mut buf = [0u16; 512];
    loop {
        let mut len = buf.len() as u32;
        let res = unsafe { RegEnumKeyExW(parent, idx, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
        if res != ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
        idx += 1;
    }
    out
}

fn open_hkcu(subkey: &str, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    let mut h = HKEY::default();
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(subkey), Some(0), access, &mut h) };
    (res == ERROR_SUCCESS).then_some(h)
}

fn check_leaf(parent: HKEY, name: &str, active: &mut BTreeSet<String>) {
    let mut h = HKEY::default();
    if unsafe { RegOpenKeyExW(parent, &HSTRING::from(name), Some(0), KEY_QUERY_VALUE, &mut h) } == ERROR_SUCCESS {
        let start = read_qword(h, w!("LastUsedTimeStart"));
        let stop = read_qword(h, w!("LastUsedTimeStop"));
        unsafe { let _ = RegCloseKey(h); }
        if is_in_use(start, stop) {
            let label = clean_app_name(name);
            if !label.is_empty() {
                active.insert(label);
            }
        }
    }
}

fn read_consent_store(base: &str) -> Vec<String> {
    let mut active = BTreeSet::new();
    let Some(root) = open_hkcu(base, KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE) else {
        return Vec::new();
    };
    for name in enum_subkeys(root) {
        if name.eq_ignore_ascii_case("NonPackaged") {
            let np_path = format!("{base}\\NonPackaged");
            if let Some(np) = open_hkcu(&np_path, KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE) {
                for app in enum_subkeys(np) {
                    check_leaf(np, &app, &mut active);
                }
                unsafe { let _ = RegCloseKey(np); }
            }
        } else {
            check_leaf(root, &name, &mut active);
        }
    }
    unsafe { let _ = RegCloseKey(root); }
    active.into_iter().collect()
}

/// Reads current active camera/mic users and microphone mute state.
pub fn poll(mic_muted: bool) -> PrivacySnapshot {
    PrivacySnapshot {
        cam_apps: read_consent_store(CONSENT_WEBCAM),
        mic_apps: read_consent_store(CONSENT_MIC),
        mic_muted,
    }
}

fn current_snapshot() -> PrivacySnapshot {
    let audio = Audio::new().ok();
    let muted = audio.as_ref().and_then(Audio::mic_muted).unwrap_or(false);
    let mut snap = poll(muted);
    if let Some(a) = &audio {
        for exe in a.active_capture_exes() {
            if let Some(label) = Path::new(&exe).file_stem().and_then(|s| s.to_str()).map(friendly_exe)
                && !label.is_empty() && !snap.mic_apps.contains(&label)
            {
                snap.mic_apps.push(label);
            }
        }
    }
    super::camera_sensor::merge_camera_apps(&mut snap.cam_apps, &super::camera_sensor::live_camera_apps());
    snap.cam_apps.sort_unstable();
    snap.mic_apps.sort_unstable();
    snap
}

/// Watches Windows ConsentStore registry subtrees for active camera/microphone usage.
pub struct PrivacyWatch {
    stop_handle: isize,
    thread: Option<JoinHandle<()>>,
}

impl PrivacyWatch {
    pub fn start(tx: EventSender) -> Self {
        let stop_ev = unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default();
        let stop_raw = stop_ev.0 as isize;
        let thread = thread::Builder::new()
            .name("privacy-watch".into())
            .spawn(move || watch_loop(stop_raw, tx))
            .ok();
        Self { stop_handle: stop_raw, thread }
    }
}

impl Drop for PrivacyWatch {
    fn drop(&mut self) {
        if self.stop_handle != 0 {
            let h = HANDLE(self.stop_handle as *mut _);
            unsafe {
                let _ = SetEvent(h);
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

fn arm_notify(key: Option<HKEY>, ev: HANDLE) {
    if let Some(k) = key {
        unsafe { let _ = RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, Some(ev), true); }
    }
}

fn watch_loop(stop_raw: isize, tx: EventSender) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let (stop_ev, reg_ev) = (HANDLE(stop_raw as *mut _), unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default());
    let sens_ev = unsafe { CreateEventW(None, true, false, None) }.unwrap_or_default();
    let (cam_k, mic_k) = (open_hkcu(CONSENT_WEBCAM, KEY_NOTIFY), open_hkcu(CONSENT_MIC, KEY_NOTIFY));
    let _cam_mon = super::camera_sensor::CameraSensorMonitor::start(sens_ev.0 as isize);
    let mut last = current_snapshot();
    tx.send(AppEvent::Privacy(last.clone()));
    loop {
        arm_notify(cam_k, reg_ev);
        arm_notify(mic_k, reg_ev);
        if unsafe { WaitForMultipleObjects(&[stop_ev, reg_ev, sens_ev], false, WAIT_POLL_MS) } == WAIT_OBJECT_0 { break; }
        unsafe { let _ = (ResetEvent(reg_ev), ResetEvent(sens_ev)); }
        let now = current_snapshot();
        if now != last {
            crate::log::debug(&format!("privacy changed: {now:?}"));
            last = now.clone();
            tx.send(AppEvent::Privacy(now));
        }
    }
    for k in [cam_k, mic_k].into_iter().flatten() { unsafe { let _ = RegCloseKey(k); } }
    for h in [reg_ev, sens_ev] { if !h.is_invalid() { unsafe { let _ = CloseHandle(h); } } }
    if com_ok { unsafe { CoUninitialize(); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_times_identify_active_sensors_only_while_unstopped() {
        assert!(!is_in_use(0, 0));
        assert!(is_in_use(133_500_000, 0));
        assert!(is_in_use(133_500_500, 133_500_000));
        assert!(!is_in_use(133_500_000, 133_500_999));
    }

    #[test]
    fn clean_app_name_formats_nonpackaged_and_store_ids() {
        assert_eq!(clean_app_name(r"C:#Program Files#Google#Chrome#Application#chrome.exe"), "Chrome");
        assert_eq!(clean_app_name(r"C:#Users#dev#AppData#Roaming#Zoom#bin#Zoom.exe"), "Zoom");
        assert_eq!(clean_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "Camera");
        assert_eq!(clean_app_name(r"C:#Tools#obs64.exe"), "OBS");
    }

    #[test]
    fn summary_formats_active_app_and_sensors() {
        let mut s = PrivacySnapshot::default();
        assert_eq!(s.summary(), None);
        s.mic_apps.push("Discord".into());
        assert_eq!(s.summary().as_deref(), Some("Discord · Mic"));
        s.cam_apps.push("Zoom".into());
        assert_eq!(s.summary().as_deref(), Some("Zoom · Cam & Mic"));
    }
}
