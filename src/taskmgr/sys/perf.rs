//! Machine-wide CPU, memory, network, disk, and GPU/NVML performance readers.

use std::ffi::c_void;

use windows::Win32::Foundation::{FILETIME, FreeLibrary, HMODULE};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{PCWSTR, s, w};

fn ft(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// (idle, kernel + user) in 100 ns units; kernel includes idle.
pub fn system_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some((ft(idle), ft(kernel) + ft(user)))
}

/// Machine CPU % between two `system_times` readings.
pub fn system_cpu(prev: (u64, u64), cur: (u64, u64)) -> f32 {
    let idle = cur.0.saturating_sub(prev.0) as f64;
    let total = cur.1.saturating_sub(prev.1) as f64;
    if total <= 0.0 {
        return 0.0;
    }
    ((1.0 - idle / total) * 100.0).clamp(0.0, 100.0) as f32
}

/// (used, total) physical memory in bytes.
pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys),
        Err(_) => (0, 0),
    }
}

/// Total octets moved on hardware interfaces that are up.
pub fn net_octets() -> u64 {
    let (down, up) = net_octets_each_way();
    down + up
}

/// Octets received and sent on hardware interfaces that are up. Filter-layer
/// duplicates (QoS, WFP) and loopback are skipped so nothing counts twice.
pub fn net_octets_each_way() -> (u64, u64) {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const LOOPBACK: u32 = 24;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return (0, 0);
    }
    let total = unsafe {
        let t = &*table;
        std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize)
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                r.Type != LOOPBACK && r.OperStatus == IfOperStatusUp && f & HARDWARE != 0 && f & FILTER == 0
            })
            .fold((0, 0), |(down, up), r| (down + r.InOctets, up + r.OutOctets))
    };
    unsafe { FreeMibTable(table as *const c_void) };
    total
}

/// PDH query for GPU engines and total disk throughput.
pub struct Pdh {
    query: PDH_HQUERY,
    gpu: Option<PDH_HCOUNTER>,
    disk: Option<PDH_HCOUNTER>,
}

impl Pdh {
    pub fn open() -> Option<Pdh> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: PCWSTR| {
            let mut c = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut c) } == 0).then_some(c)
        };
        let gpu = add(w!("\\GPU Engine(*)\\Utilization Percentage"));
        let disk = add(w!("\\PhysicalDisk(_Total)\\Disk Bytes/sec"));
        Some(Pdh { query, gpu, disk })
    }

    pub fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    pub fn disk_bps(&self) -> u64 {
        let Some(c) = self.disk else { return 0 };
        let mut v = PDH_FMT_COUNTERVALUE::default();
        if unsafe { PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, None, &mut v) } != 0 {
            return 0;
        }
        unsafe { v.Anonymous.doubleValue }.max(0.0) as u64
    }

    /// (instance name, utilisation %) for every GPU engine instance.
    pub fn gpu_instances(&self) -> Vec<(String, f64)> {
        let Some(c) = self.gpu else { return Vec::new() };
        let (mut size, mut count) = (0u32, 0u32);
        let st = unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
        if st != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }
        // u64 storage keeps the item array 8-byte aligned.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if unsafe { PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) } != 0 {
            return Vec::new();
        }
        unsafe { std::slice::from_raw_parts(items, count as usize) }
            .iter()
            .filter(|i| i.FmtValue.CStatus == 0)
            .map(|i| {
                let name = unsafe { i.szName.to_string() }.unwrap_or_default();
                (name, unsafe { i.FmtValue.Anonymous.doubleValue })
            })
            .collect()
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Low part of the LUID of the first NVIDIA adapter, if there is one.
pub fn nvidia_luid() -> Option<u32> {
    const NVIDIA: u32 = 0x10DE;
    let f: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    (0..8).find_map(|i| {
        let d = unsafe { f.EnumAdapters1(i).ok()?.GetDesc1().ok()? };
        (d.VendorId == NVIDIA).then_some(d.AdapterLuid.LowPart)
    })
}

type NvmlFn0 = unsafe extern "C" fn() -> i32;
type NvmlHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvmlTemp = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

/// NVIDIA temperature through nvml.dll, loaded at runtime.
pub struct Nvml {
    lib: HMODULE,
    device: *mut c_void,
    temp: NvmlTemp,
    shutdown: NvmlFn0,
}

impl Nvml {
    pub fn load() -> Option<Nvml> {
        let lib = unsafe { LoadLibraryW(w!("nvml.dll")) }.ok()?;
        let n = unsafe { Self::bind(lib) };
        if n.is_none() {
            unsafe {
                let _ = FreeLibrary(lib);
            }
        }
        n
    }

    unsafe fn bind(lib: HMODULE) -> Option<Nvml> {
        unsafe {
            let init: NvmlFn0 = std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?);
            let handle: NvmlHandle = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let temp: NvmlTemp = std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetTemperature"))?);
            let shutdown: NvmlFn0 = std::mem::transmute(GetProcAddress(lib, s!("nvmlShutdown"))?);
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            if handle(0, &mut device) != 0 {
                shutdown();
                return None;
            }
            Some(Nvml { lib, device, temp, shutdown })
        }
    }

    pub fn temperature(&self) -> Option<u32> {
        const NVML_TEMPERATURE_GPU: u32 = 0;
        let mut t = 0u32;
        (unsafe { (self.temp)(self.device, NVML_TEMPERATURE_GPU, &mut t) } == 0).then_some(t)
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            let _ = FreeLibrary(self.lib);
        }
    }
}
