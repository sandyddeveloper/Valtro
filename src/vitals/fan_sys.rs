//! Standard Windows `PowrProf` cooling policy guard and LHM/Win32_Fan readers.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::System::Power::{
    PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, PowerWriteDCValueIndex,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE};
use windows::core::{BSTR, GUID, w};

use super::{ComGuard, connect_wmi};

const SUB_PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const GUID_SYSCOOLPOL: GUID = GUID::from_u128(0x94d3a615_a399_427e_ad62_d6b0b5e571f6);
const GUID_PROCTHROTTLEMAX: GUID = GUID::from_u128(0xbc5038f7_23e0_4960_96da_33abaf5935ec);

/// Saves active Windows power cooling/boost indices and restores them automatically on exit.
pub(super) struct SavedPower {
    scheme: GUID,
    ac_cool: u32,
    dc_cool: u32,
    ac_max: u32,
    dc_max: u32,
}

impl SavedPower {
    pub fn engage_cooldown() -> Option<Self> {
        let mut ptr: *mut GUID = std::ptr::null_mut();
        unsafe { PowerGetActiveScheme(None, &mut ptr).ok().ok()? };
        if ptr.is_null() {
            return None;
        }
        let scheme = unsafe { *ptr };
        unsafe { let _ = LocalFree(Some(HLOCAL(ptr.cast()))); }
        let (mut ac_cool, mut dc_cool, mut ac_max, mut dc_max) = (1u32, 0u32, 100u32, 100u32);
        unsafe {
            let _ = PowerReadACValueIndex(None, Some(&scheme), Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), &mut ac_cool);
            let _ = PowerReadDCValueIndex(None, Some(&scheme), Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), &mut dc_cool);
            let _ = PowerReadACValueIndex(None, Some(&scheme), Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), &mut ac_max);
            let _ = PowerReadDCValueIndex(None, Some(&scheme), Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), &mut dc_max);
            let _ = PowerWriteACValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), 1);
            let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), 1);
            let _ = PowerWriteACValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), 65);
            let _ = PowerWriteDCValueIndex(None, &scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), 60);
            let _ = PowerSetActiveScheme(None, Some(&scheme));
        }
        Some(Self { scheme, ac_cool, dc_cool, ac_max, dc_max })
    }

    pub fn restore(&self) {
        unsafe {
            let _ = PowerWriteACValueIndex(None, &self.scheme, Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), self.ac_cool);
            let _ = PowerWriteDCValueIndex(None, &self.scheme, Some(&SUB_PROCESSOR), Some(&GUID_SYSCOOLPOL), self.dc_cool);
            let _ = PowerWriteACValueIndex(None, &self.scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), self.ac_max);
            let _ = PowerWriteDCValueIndex(None, &self.scheme, Some(&SUB_PROCESSOR), Some(&GUID_PROCTHROTTLEMAX), self.dc_max);
            let _ = PowerSetActiveScheme(None, Some(&self.scheme));
        }
    }
}

pub(super) fn read_lhm_fan() -> (Option<u32>, Option<u8>) {
    let _com = ComGuard::init();
    let Some(svc) = connect_wmi(r"root\LibreHardwareMonitor").or_else(|| connect_wmi(r"root\OpenHardwareMonitor")) else {
        return (None, None);
    };
    let Ok(it) = (unsafe {
        svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT SensorType, Value FROM Sensor WHERE SensorType='Fan' OR SensorType='Control'"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    }) else {
        return (None, None);
    };
    let (mut rpm, mut pct): (Option<u32>, Option<u8>) = (None, None);
    loop {
        let mut row = [None];
        let mut got = 0u32;
        if unsafe { it.Next(WBEM_INFINITE, &mut row, &mut got) }.is_err() || got == 0 {
            break;
        }
        let Some(obj) = row[0].take() else { break };
        let (mut ty, mut val) = (VARIANT::default(), VARIANT::default());
        unsafe {
            let _ = obj.Get(w!("SensorType"), 0, &mut ty, None, None);
            let _ = obj.Get(w!("Value"), 0, &mut val, None, None);
        }
        if let Ok(v) = val.to_string().trim().parse::<f32>() {
            match ty.to_string().as_str() {
                "Fan" if v > 0.0 => rpm = Some(rpm.map_or(v.round() as u32, |p| p.max(v.round() as u32))),
                "Control" if (0.0..=100.0).contains(&v) => pct = Some(pct.map_or(v.round() as u8, |p| p.max(v.round() as u8))),
                _ => {}
            }
        }
    }
    (rpm, pct)
}

pub(super) fn read_win32_fan_rpm() -> Option<u32> {
    let _com = ComGuard::init();
    let svc = connect_wmi(r"root\CIMV2")?;
    let it = unsafe {
        svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT DesiredSpeed FROM Win32_Fan"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)
    }
    .ok()?;
    let mut row = [None];
    let mut got = 0u32;
    unsafe { it.Next(WBEM_INFINITE, &mut row, &mut got).ok().ok()? };
    let obj = row[0].take()?;
    let mut v = VARIANT::default();
    unsafe { obj.Get(w!("DesiredSpeed"), 0, &mut v, None, None).ok()? };
    u32::try_from(&v).ok().filter(|&s| s > 0)
}
