//! Real-time camera stream detection via Media Foundation FrameServer (`IMFSensorActivityMonitor`).
//! Windows 11 (e.g. 24H2/26H2) migrated camera access history to a protected database and often stops
//! writing `LastUsedTimeStart`/`LastUsedTimeStop` under `ConsentStore\webcam`; monitoring
//! FrameServer sensor activity directly catches Store/UWP (Camera) and Win32 apps instantaneously.

use std::path::Path;
use std::sync::Mutex;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HANDLE};
use windows::Win32::Media::MediaFoundation::{
    IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback, IMFSensorActivitiesReportCallback_Impl,
    IMFSensorActivityMonitor, MFCreateSensorActivityMonitor, MFSTARTUP_FULL, MFShutdown, MFStartup, MF_VERSION,
};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SetEvent};
use windows::core::{PWSTR, Ref, Result, implement};

static LIVE_CAMERA_APPS: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// Active camera app labels currently streaming through Media Foundation FrameServer.
pub(super) fn live_camera_apps() -> Vec<String> {
    LIVE_CAMERA_APPS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Appends unique non-empty app labels from `extra` into `target`.
pub(super) fn merge_camera_apps(target: &mut Vec<String>, extra: &[String]) {
    for app in extra {
        if !app.is_empty() && !target.contains(app) {
            target.push(app.clone());
        }
    }
}

/// Keeps an active `IMFSensorActivityMonitor` subscription for the lifetime of `PrivacyWatch`.
pub(super) struct CameraSensorMonitor {
    monitor: Option<IMFSensorActivityMonitor>,
    mf_started: bool,
}

impl CameraSensorMonitor {
    /// Starts monitoring camera stream states and signals `wake_raw` whenever active streams change.
    pub(super) fn start(wake_raw: isize) -> Self {
        *LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vec::new());
        let mf_started = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_ok();
        let monitor = if mf_started {
            let cb: IMFSensorActivitiesReportCallback = SensorCallback { wake_raw }.into();
            unsafe { MFCreateSensorActivityMonitor(&cb) }.ok().and_then(|mon| {
                unsafe { mon.Start() }.ok()?;
                Some(mon)
            })
        } else {
            None
        };
        crate::log::debug(&format!("camera_sensor start: mf_started={mf_started} monitor={}", monitor.is_some()));
        Self { monitor, mf_started }
    }
}

impl Drop for CameraSensorMonitor {
    fn drop(&mut self) {
        if let Some(mon) = self.monitor.take() {
            unsafe { let _ = mon.Stop(); }
        }
        *LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if self.mf_started {
            unsafe { let _ = MFShutdown(); }
        }
    }
}

#[implement(IMFSensorActivitiesReportCallback)]
struct SensorCallback {
    wake_raw: isize,
}

impl IMFSensorActivitiesReportCallback_Impl for SensorCallback_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let pids = report.as_ref().map(collect_streaming_pids).unwrap_or_default();
        let apps = apps_from_pids(&pids);
        let changed = {
            let mut slot = LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner());
            let prev = slot.as_deref().unwrap_or(&[]);
            let diff = prev != apps.as_slice();
            if diff {
                crate::log::debug(&format!("camera_sensor report: pids={pids:?} apps={apps:?}"));
            }
            *slot = Some(apps);
            diff
        };
        if changed && self.wake_raw != 0 {
            unsafe { let _ = SetEvent(HANDLE(self.wake_raw as *mut _)); }
        }
        Ok(())
    }
}

fn collect_streaming_pids(report: &IMFSensorActivitiesReport) -> Vec<u32> {
    let mut pids = Vec::new();
    let count = unsafe { report.GetCount() }.unwrap_or(0);
    for i in 0..count {
        let Ok(sensor) = (unsafe { report.GetActivityReport(i) }) else { continue };
        let procs = unsafe { sensor.GetProcessCount() }.unwrap_or(0);
        for j in 0..procs {
            let Ok(proc_act) = (unsafe { sensor.GetProcessActivity(j) }) else { continue };
            let streaming = unsafe { proc_act.GetStreamingState() }.is_ok_and(|b| b.as_bool());
            if streaming
                && let Ok(pid) = unsafe { proc_act.GetProcessId() }
                && pid != 0 && !pids.contains(&pid)
            {
                pids.push(pid);
            }
        }
    }
    pids
}

fn apps_from_pids(pids: &[u32]) -> Vec<String> {
    let mut apps = Vec::new();
    for &pid in pids {
        let label = app_label_for_pid(pid);
        if !label.is_empty() && !apps.contains(&label) {
            apps.push(label);
        }
    }
    apps
}

fn app_label_for_pid(pid: u32) -> String {
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => {
            let pfn = package_family_name(h);
            unsafe { let _ = CloseHandle(h); }
            if let Some(family) = pfn {
                return super::privacy::clean_app_name(&family);
            }
            if let Some(path) = crate::task_manager::sys::exe_path(pid) {
                return label_from_exe_path(&path);
            }
            String::new()
        }
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => "Camera".to_string(),
        Err(_) => String::new(),
    }
}

fn package_family_name(hprocess: HANDLE) -> Option<String> {
    let mut len = 0u32;
    let err = unsafe { GetPackageFamilyName(hprocess, &mut len, None) };
    if err != ERROR_INSUFFICIENT_BUFFER || len <= 1 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let err = unsafe { GetPackageFamilyName(hprocess, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    if err != ERROR_SUCCESS || len <= 1 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..(len - 1) as usize]);
    (!s.is_empty()).then_some(s)
}

fn label_from_exe_path(path: &str) -> String {
    let stem = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path);
    let clean = super::privacy::friendly_exe(stem);
    if clean.is_empty() { "Camera".to_string() } else { clean }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_from_exe_path_formats_camera_and_desktop_browsers() {
        assert_eq!(
            label_from_exe_path(r"C:\Program Files\WindowsApps\Microsoft.WindowsCamera_2026.2610.4.0_x64__8wekyb3d8bbwe\WindowsCamera.exe"),
            "Camera"
        );
        assert_eq!(
            label_from_exe_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            "Chrome"
        );
        assert_eq!(label_from_exe_path(r"C:\Tools\obs64.exe"), "OBS");
    }

    #[test]
    fn merge_camera_apps_deduplicates_preserving_order() {
        let mut target = vec!["Chrome".to_string()];
        merge_camera_apps(&mut target, &["Camera".into(), "Chrome".into(), "".into(), "Zoom".into()]);
        assert_eq!(target, vec!["Chrome", "Camera", "Zoom"]);
    }

    #[test]
    fn live_camera_apps_is_empty_when_monitor_is_stopped() {
        *LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        assert!(live_camera_apps().is_empty());
        *LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(vec!["Camera".to_string()]);
        assert_eq!(live_camera_apps(), vec!["Camera"]);
        *LIVE_CAMERA_APPS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
