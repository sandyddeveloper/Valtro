//! System heat, GPU heat, RAM thermal zone, and throttling readers.

use std::ffi::c_void;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE};
use windows::core::{BSTR, PCWSTR, s, w};

use crate::task_manager::sys::{Nvml, memory};

use super::{ComGuard, connect_wmi};

/// Snapshot of thermal zones, GPU temp, RAM load, and throttling status.
#[derive(Clone, Debug, Default)]
pub struct ThermalReading {
    pub system_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub ram_temp_c: Option<f32>,
    pub throttling: bool,
    pub ram_used: u64,
    pub ram_total: u64,
}

/// Converts tenth-Kelvin ACPI / PDH readings (`3502` -> `77.05 °C`), rejecting corrupt spikes.
pub(crate) fn tenth_kelvin_to_c(raw: f64) -> Option<f32> {
    if !(2000.0..=4500.0).contains(&raw) {
        return None;
    }
    Some((raw / 10.0 - 273.15) as f32)
}

/// Returns true when a thermal zone or sensor label denotes memory / DIMM heat.
pub(crate) fn is_ram_sensor_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("dimm") || lower.contains("dram") || lower.contains("ddr") || lower.contains("mem") || lower.contains("ram") || lower.contains("spd")
}

/// Minimal AMD ADL loader (`atiadlxx.dll`) using the same zero-bloat pattern as `Nvml`.
pub struct AmdThermal {
    lib: HMODULE,
    ctx: *mut c_void,
    temp_fn: unsafe extern "C" fn(*mut c_void, i32, i32, *mut i32) -> i32,
    destroy: unsafe extern "C" fn(*mut c_void) -> i32,
    adapter_idx: i32,
}

type AdlCreate = unsafe extern "C" fn(Option<unsafe extern "C" fn(i32) -> *mut c_void>, i32, *mut *mut c_void) -> i32;
type AdlDestroy = unsafe extern "C" fn(*mut c_void) -> i32;
type AdlNum = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type AdlTemp = unsafe extern "C" fn(*mut c_void, i32, i32, *mut i32) -> i32;

unsafe extern "C" fn adl_alloc(bytes: i32) -> *mut c_void {
    unsafe { libc_malloc(bytes.max(1) as usize) }
}

unsafe fn libc_malloc(bytes: usize) -> *mut c_void {
    let boxed = vec![0u8; bytes].into_boxed_slice();
    Box::into_raw(boxed).cast()
}

impl AmdThermal {
    pub fn load() -> Option<Self> {
        let lib = unsafe { LoadLibraryW(w!("atiadlxx.dll")) }.ok()?;
        let res = unsafe { Self::bind(lib) };
        if res.is_none() {
            unsafe { let _ = FreeLibrary(lib); }
        }
        res
    }

    unsafe fn bind(lib: HMODULE) -> Option<Self> {
        let create: AdlCreate = unsafe { std::mem::transmute(GetProcAddress(lib, s!("ADL2_Main_Control_Create"))?) };
        let destroy: AdlDestroy = unsafe { std::mem::transmute(GetProcAddress(lib, s!("ADL2_Main_Control_Destroy"))?) };
        let num_fn: AdlNum = unsafe { std::mem::transmute(GetProcAddress(lib, s!("ADL2_Adapter_NumberOfAdapters_Get"))?) };
        let temp_fn: AdlTemp = unsafe { std::mem::transmute(GetProcAddress(lib, s!("ADL2_OverdriveN_Temperature_Get"))?) };
        let mut ctx = std::ptr::null_mut();
        if unsafe { create(Some(adl_alloc), 1, &mut ctx) } != 0 || ctx.is_null() {
            return None;
        }
        let mut count = 0i32;
        if unsafe { num_fn(ctx, &mut count) } != 0 || count <= 0 {
            unsafe { destroy(ctx); }
            return None;
        }
        Some(Self { lib, ctx, temp_fn, destroy, adapter_idx: 0 })
    }

    pub fn temperature(&self) -> Option<f32> {
        let mut milli_c = 0i32;
        let rc = unsafe { (self.temp_fn)(self.ctx, self.adapter_idx, 1, &mut milli_c) };
        (rc == 0 && (5_000..=130_000).contains(&milli_c)).then(|| milli_c as f32 / 1000.0)
    }
}

impl Drop for AmdThermal {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.ctx);
            let _ = FreeLibrary(self.lib);
        }
    }
}

/// Persistent PDH query + GPU thermal handle kept alive while Vitals sampling runs.
pub struct ThermalReader {
    query: Option<PDH_HQUERY>,
    hi_temp: Option<PDH_HCOUNTER>,
    temp: Option<PDH_HCOUNTER>,
    throttle: Option<PDH_HCOUNTER>,
    nvml: Option<Nvml>,
    amd: Option<AmdThermal>,
}

impl ThermalReader {
    pub fn open() -> Self {
        let mut query = PDH_HQUERY::default();
        let ok = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } == 0;
        let add = |q: PDH_HQUERY, path: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(q, path, 0, &mut c) } == 0).then_some(c)
        };
        let (q, hi_temp, temp, throttle) = if ok {
            (
                Some(query),
                add(query, w!("\\Thermal Zone Information(*)\\High Precision Temperature")),
                add(query, w!("\\Thermal Zone Information(*)\\Temperature")),
                add(query, w!("\\Thermal Zone Information(_Total)\\Throttle Reasons")),
            )
        } else {
            (None, None, None, None)
        };
        if let Some(qh) = q {
            unsafe { PdhCollectQueryData(qh) };
        }
        Self { query: q, hi_temp, temp, throttle, nvml: Nvml::load(), amd: AmdThermal::load() }
    }

    pub fn sample(&self, use_lhm: bool) -> ThermalReading {
        let (ram_used, ram_total) = memory();
        let mut sys_max: Option<f32> = None;
        let mut ram_temp_c: Option<f32> = None;
        let mut throttling = false;

        if let Some(q) = self.query {
            unsafe { PdhCollectQueryData(q) };
            let zones = self
                .hi_temp
                .map(|c| pdh_items(c))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| self.temp.map(|c| pdh_items(c).into_iter().map(|(n, v)| (n, v * 10.0)).collect()).unwrap_or_default());
            for (name, raw) in zones {
                if let Some(c) = tenth_kelvin_to_c(raw) {
                    if is_ram_sensor_name(&name) {
                        ram_temp_c = Some(ram_temp_c.map_or(c, |p| p.max(c)));
                    } else {
                        sys_max = Some(sys_max.map_or(c, |p| p.max(c)));
                    }
                }
            }
            if let Some(th) = self.throttle {
                throttling = pdh_scalar(th).is_some_and(|v| v >= 1.0);
            }
        }
        let gpu_temp_c = self.nvml.as_ref().and_then(Nvml::temperature).map(|t| t as f32).or_else(|| self.amd.as_ref().and_then(AmdThermal::temperature));
        if use_lhm {
            let (lhm_sys, lhm_ram) = read_lhm_temps();
            if lhm_sys.is_some() {
                sys_max = lhm_sys.or(sys_max);
            }
            if ram_temp_c.is_none() {
                ram_temp_c = lhm_ram;
            }
        }
        if sys_max.is_none() {
            sys_max = gpu_temp_c;
        }
        ThermalReading { system_temp_c: sys_max, gpu_temp_c, ram_temp_c, throttling, ram_used, ram_total }
    }
}

impl Drop for ThermalReader {
    fn drop(&mut self) {
        if let Some(q) = self.query {
            unsafe { PdhCloseQuery(q) };
        }
    }
}

fn pdh_scalar(c: PDH_HCOUNTER) -> Option<f64> {
    let mut v = PDH_FMT_COUNTERVALUE::default();
    (unsafe { PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, None, &mut v) } == 0).then(|| unsafe { v.Anonymous.doubleValue })
}

fn pdh_items(c: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut size, mut count) = (0u32, 0u32);
    if unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None) } != PDH_MORE_DATA || size == 0 {
        return Vec::new();
    }
    let item = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let mut buf = vec![0u8; size as usize + item];
    let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    if unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(ptr)) } != 0 {
        return Vec::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, count as usize) };
    slice
        .iter()
        .map(|it| (unsafe { it.szName.to_string().unwrap_or_default() }, unsafe { it.FmtValue.Anonymous.doubleValue }))
        .collect()
}

fn read_lhm_temps() -> (Option<f32>, Option<f32>) {
    let _com = ComGuard::init();
    let svc = match connect_wmi(r"root\LibreHardwareMonitor").or_else(|| connect_wmi(r"root\OpenHardwareMonitor")) {
        Some(s) => s,
        None => return (None, None),
    };
    let Ok(it) = (unsafe {
        svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT Name, Value FROM Sensor WHERE SensorType='Temperature'"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    }) else {
        return (None, None);
    };
    let (mut sys_max, mut ram_max): (Option<f32>, Option<f32>) = (None, None);
    loop {
        let mut row = [None];
        let mut got = 0u32;
        if unsafe { it.Next(WBEM_INFINITE, &mut row, &mut got) }.is_err() || got == 0 {
            break;
        }
        let Some(obj) = row[0].take() else { break };
        let (mut name_v, mut val_v) = (VARIANT::default(), VARIANT::default());
        unsafe {
            let _ = obj.Get(w!("Name"), 0, &mut name_v, None, None);
            let _ = obj.Get(w!("Value"), 0, &mut val_v, None, None);
        }
        let name = name_v.to_string();
        if let Ok(val) = val_v.to_string().trim().parse::<f32>()
            && (5.0..=130.0).contains(&val)
        {
            if is_ram_sensor_name(&name) {
                ram_max = Some(ram_max.map_or(val, |p| p.max(val)));
            } else {
                sys_max = Some(sys_max.map_or(val, |p| p.max(val)));
            }
        }
    }
    (sys_max, ram_max)
}
