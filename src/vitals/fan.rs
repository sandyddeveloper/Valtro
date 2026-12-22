//! Capability-aware laptop fan speed probe, manual fan control, and Cooldown loop.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{s, w};

use super::fan_sys::{SavedPower, read_lhm_fan, read_win32_fan_rpm};
use super::oem::OemFan;
use super::{FanMode, FanSupport, laptop_model};

const COOLDOWN_MAX_RUN: Duration = Duration::from_secs(300);
const HYSTERESIS_C: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FanBackendKind {
    LibreHwMon,
    OemWmi,
    Nvml,
    WmiReadOnly,
    Unsupported,
}

/// Computes target fan duty % for smart adaptive Cooldown given current temperature and target °C.
pub(crate) fn adaptive_cooldown_pct(temp_c: f32, target_c: u32) -> u8 {
    let over = temp_c - target_c as f32;
    if over >= 18.0 {
        100
    } else if over >= 10.0 {
        90
    } else if over >= 3.0 {
        80
    } else if over > 0.0 {
        70
    } else {
        55
    }
}

struct NvmlFan {
    lib: HMODULE,
    dev: *mut c_void,
    get_speed: unsafe extern "C" fn(*mut c_void, *mut u32) -> i32,
    set_speed: Option<unsafe extern "C" fn(*mut c_void, u32, u32) -> i32>,
    set_default: Option<unsafe extern "C" fn(*mut c_void, u32) -> i32>,
    shutdown: unsafe extern "C" fn() -> i32,
}

impl NvmlFan {
    fn open() -> Option<Self> {
        let lib = unsafe { LoadLibraryW(w!("nvml.dll")) }.ok()?;
        let res = unsafe { Self::bind(lib) };
        if res.is_none() {
            unsafe { let _ = FreeLibrary(lib); }
        }
        res
    }

    unsafe fn bind(lib: HMODULE) -> Option<Self> {
        type Fn0 = unsafe extern "C" fn() -> i32;
        type FnHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
        type FnGet = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
        type FnSet = unsafe extern "C" fn(*mut c_void, u32, u32) -> i32;
        type FnDef = unsafe extern "C" fn(*mut c_void, u32) -> i32;
        let init: Fn0 = unsafe { std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?) };
        let handle: FnHandle = unsafe { std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?) };
        let get_speed: FnGet = unsafe { std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetFanSpeed"))?) };
        let shutdown: Fn0 = unsafe { std::mem::transmute(GetProcAddress(lib, s!("nvmlShutdown"))?) };
        if unsafe { init() } != 0 {
            return None;
        }
        let mut dev = std::ptr::null_mut();
        let mut speed = 0u32;
        if unsafe { handle(0, &mut dev) } != 0 || unsafe { get_speed(dev, &mut speed) } != 0 {
            unsafe { shutdown(); }
            return None;
        }
        let set_speed = unsafe { GetProcAddress(lib, s!("nvmlDeviceSetFanSpeed_v2")).map(|p| std::mem::transmute::<_, FnSet>(p)) };
        let set_default = unsafe { GetProcAddress(lib, s!("nvmlDeviceSetDefaultFanSpeed_v2")).map(|p| std::mem::transmute::<_, FnDef>(p)) };
        Some(Self { lib, dev, get_speed, set_speed, set_default, shutdown })
    }

    fn read_pct(&self) -> Option<u8> {
        let mut speed = 0u32;
        (unsafe { (self.get_speed)(self.dev, &mut speed) } == 0).then(|| speed.min(100) as u8)
    }

    fn controllable(&self) -> bool {
        self.set_speed.is_some()
    }

    fn set_pct(&self, pct: u8) -> bool {
        let Some(f) = self.set_speed else { return false };
        unsafe { f(self.dev, 0, pct.clamp(30, 100) as u32) == 0 }
    }

    fn restore_auto(&self) {
        if let Some(f) = self.set_default {
            unsafe { let _ = f(self.dev, 0); }
        }
    }
}

impl Drop for NvmlFan {
    fn drop(&mut self) {
        self.restore_auto();
        unsafe {
            (self.shutdown)();
            let _ = FreeLibrary(self.lib);
        }
    }
}

/// Active fan & cooldown runtime controller owned by `VitalsSampler`.
pub struct FanController {
    pub support: FanSupport,
    pub backend: FanBackendKind,
    nvml: Option<NvmlFan>,
    oem: Option<OemFan>,
    power_guard: Option<SavedPower>,
    pub mode: FanMode,
    pub cooling_since: Option<Instant>,
    pub power_cooldown: bool,
    pub target_c: u32,
}

impl FanController {
    pub fn open(mode: FanMode, power_cooldown: bool, target_c: u32) -> Self {
        let model = laptop_model().to_string();
        let (support, backend, nvml, oem) = detect_fan(&model);
        Self { support, backend, nvml, oem, power_guard: None, mode, cooling_since: None, power_cooldown, target_c: target_c.clamp(40, 85) }
    }

    pub fn uses_lhm(&self) -> bool {
        self.backend == FanBackendKind::LibreHwMon
    }

    pub fn set_mode(&mut self, mode: FanMode) {
        self.mode = mode;
        if let Some(n) = &self.nvml {
            match mode {
                FanMode::Manual(p) if self.cooling_since.is_none() => { let _ = n.set_pct(p); }
                FanMode::Auto if self.cooling_since.is_none() => n.restore_auto(),
                _ => {}
            }
        }
        if let Some(o) = &self.oem
            && self.cooling_since.is_none()
        {
            let _ = o.set_boost(matches!(mode, FanMode::Manual(p) if p >= 80));
        }
    }

    pub fn set_cooldown(&mut self, active: bool) {
        if active {
            if !self.support.is_controllable() && !self.power_cooldown {
                return;
            }
            self.cooling_since = Some(Instant::now());
            if let Some(o) = &self.oem {
                let _ = o.set_boost(true);
            }
            if self.power_cooldown && self.power_guard.is_none() {
                self.power_guard = SavedPower::engage_cooldown();
            }
        } else {
            self.stop_cooldown();
        }
    }

    pub fn stop_cooldown(&mut self) {
        self.cooling_since = None;
        if let Some(pg) = self.power_guard.take() {
            pg.restore();
        }
        if let Some(o) = &self.oem {
            let _ = o.set_boost(matches!(self.mode, FanMode::Manual(p) if p >= 80));
        }
        if let Some(n) = &self.nvml {
            match self.mode {
                FanMode::Manual(p) => { let _ = n.set_pct(p); }
                FanMode::Auto => n.restore_auto(),
            }
        }
    }

    /// Reads current fan telemetry and steps adaptive Cooldown curves safely.
    pub fn step(&mut self, temp_c: Option<f32>) -> (Option<u32>, Option<u8>) {
        if let Some(started) = self.cooling_since {
            let timed_out = started.elapsed() >= COOLDOWN_MAX_RUN;
            let cooled = temp_c.is_some_and(|t| t <= self.target_c as f32 - HYSTERESIS_C);
            if timed_out || cooled {
                self.stop_cooldown();
            } else if let Some(n) = &self.nvml {
                let pct = adaptive_cooldown_pct(temp_c.unwrap_or(self.target_c as f32 + 10.0), self.target_c);
                let _ = n.set_pct(pct);
            }
        }
        match self.backend {
            FanBackendKind::LibreHwMon => read_lhm_fan(),
            FanBackendKind::OemWmi => (self.oem.as_ref().and_then(OemFan::read_rpm), None),
            FanBackendKind::Nvml => (None, self.nvml.as_ref().and_then(NvmlFan::read_pct)),
            FanBackendKind::WmiReadOnly => (read_win32_fan_rpm(), None),
            FanBackendKind::Unsupported => (None, None),
        }
    }
}

impl Drop for FanController {
    fn drop(&mut self) {
        self.stop_cooldown();
    }
}

fn detect_fan(model: &str) -> (FanSupport, FanBackendKind, Option<NvmlFan>, Option<OemFan>) {
    if let (Some(_), _) | (_, Some(_)) = read_lhm_fan() {
        return (FanSupport::ReadOnly { backend: "LibreHardwareMonitor".into(), count: 1 }, FanBackendKind::LibreHwMon, None, None);
    }
    if let Some(o) = OemFan::probe() {
        return (FanSupport::Controllable { backend: o.label().into(), count: 1 }, FanBackendKind::OemWmi, None, Some(o));
    }
    if let Some(n) = NvmlFan::open() {
        let support = if n.controllable() {
            FanSupport::Controllable { backend: "NVIDIA NVML".into(), count: 1 }
        } else {
            FanSupport::ReadOnly { backend: "NVIDIA NVML".into(), count: 1 }
        };
        return (support, FanBackendKind::Nvml, Some(n), None);
    }
    if read_win32_fan_rpm().is_some() {
        return (FanSupport::ReadOnly { backend: "ACPI / Win32_Fan".into(), count: 1 }, FanBackendKind::WmiReadOnly, None, None);
    }
    (FanSupport::Unsupported { model: model.to_string() }, FanBackendKind::Unsupported, None, None)
}
