//! Safe read-first OEM WMI probes for laptops exposing firmware fan telemetry or boost modes.

use std::mem::ManuallyDrop;

use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_INFINITE,
};
use windows::core::{BSTR, PCWSTR, w};

use super::{ComGuard, connect_wmi};

const ASUS_DSTS_CPU_FAN: u32 = 0x0011_0013;
const ASUS_DEVS_THROTTLE: u32 = 0x0012_0075;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OemKind {
    AsusAtk,
    LenovoLegion,
}

/// Active OEM WMI controller handle when the laptop firmware exposes verified fan telemetry.
pub struct OemFan {
    pub kind: OemKind,
    svc: IWbemServices,
    path: BSTR,
}

impl OemFan {
    pub fn probe() -> Option<Self> {
        let _com = ComGuard::init();
        let svc = connect_wmi(r"root\WMI")?;
        probe_asus(&svc).or_else(|| probe_lenovo(&svc))
    }

    pub fn label(&self) -> &'static str {
        match self.kind {
            OemKind::AsusAtk => "ASUS WMI",
            OemKind::LenovoLegion => "Lenovo WMI",
        }
    }

    pub fn read_rpm(&self) -> Option<u32> {
        let _com = ComGuard::init();
        match self.kind {
            OemKind::AsusAtk => asus_dsts(&self.svc, &self.path, ASUS_DSTS_CPU_FAN).map(|v| (v & 0xFFFF) * 100),
            OemKind::LenovoLegion => lenovo_fan_rpm(&self.svc),
        }
    }

    pub fn set_boost(&self, turbo: bool) -> bool {
        let _com = ComGuard::init();
        match self.kind {
            OemKind::AsusAtk => asus_devs(&self.svc, &self.path, ASUS_DEVS_THROTTLE, u32::from(turbo)),
            OemKind::LenovoLegion => lenovo_set_mode(&self.svc, &self.path, if turbo { 3 } else { 2 }),
        }
    }
}

fn int_variant(v: i32) -> VARIANT {
    let inner = VARIANT_0_0 { vt: VT_I4, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { lVal: v } };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(inner) } }
}

fn first_instance_path(svc: &IWbemServices, class: &str) -> Option<(IWbemClassObject, BSTR)> {
    let it = unsafe {
        svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(format!("SELECT * FROM {class}")), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)
    }
    .ok()?;
    let mut row = [None];
    let mut got = 0u32;
    unsafe { it.Next(WBEM_INFINITE, &mut row, &mut got).ok().ok()? };
    let inst = row[0].take()?;
    let mut path_v = VARIANT::default();
    unsafe { inst.Get(w!("__PATH"), 0, &mut path_v, None, None).ok()? };
    let path = path_v.to_string();
    (!path.is_empty()).then(|| (inst, BSTR::from(path)))
}

fn probe_asus(svc: &IWbemServices) -> Option<OemFan> {
    let (_, path) = first_instance_path(svc, "AsusAtkWmi_WMNB")?;
    let val = asus_dsts(svc, &path, ASUS_DSTS_CPU_FAN)?;
    ((val & 0x10000) != 0).then_some(OemFan { kind: OemKind::AsusAtk, svc: svc.clone(), path })
}

fn asus_dsts(svc: &IWbemServices, path: &BSTR, device_id: u32) -> Option<u32> {
    exec_u32(svc, path, "AsusAtkWmi_WMNB", "DSTS", w!("Device_ID"), device_id as i32, w!("device_status"))
}

fn spawn_method_in(svc: &IWbemServices, class_name: &str, method: PCWSTR) -> Option<IWbemClassObject> {
    let mut class = None;
    unsafe { svc.GetObject(&BSTR::from(class_name), Default::default(), None, Some(&mut class), None).ok()? };
    let mut in_sig = None;
    unsafe { class?.GetMethod(method, 0, &mut in_sig, std::ptr::null_mut()).ok()? };
    unsafe { in_sig?.SpawnInstance(0).ok() }
}

fn asus_devs(svc: &IWbemServices, path: &BSTR, device_id: u32, ctrl: u32) -> bool {
    let Some(in_obj) = spawn_method_in(svc, "AsusAtkWmi_WMNB", w!("DEVS")) else { return false };
    unsafe {
        let _ = in_obj.Put(w!("Device_ID"), 0, &int_variant(device_id as i32), 0);
        let _ = in_obj.Put(w!("Control_status"), 0, &int_variant(ctrl as i32), 0);
        let mut out = None;
        svc.ExecMethod(path, &BSTR::from("DEVS"), Default::default(), None, Some(&in_obj), Some(&mut out), None).is_ok()
    }
}

fn probe_lenovo(svc: &IWbemServices) -> Option<OemFan> {
    let (_, path) = first_instance_path(svc, "LENOVO_GAMEZONE_DATA")?;
    let mut out = None;
    unsafe { svc.ExecMethod(&path, &BSTR::from("GetThermalMode"), Default::default(), None, None, Some(&mut out), None).ok()? };
    Some(OemFan { kind: OemKind::LenovoLegion, svc: svc.clone(), path })
}

fn lenovo_fan_rpm(svc: &IWbemServices) -> Option<u32> {
    let (_, fan_path) = first_instance_path(svc, "LENOVO_FAN_METHOD")?;
    let mut out = None;
    unsafe { svc.ExecMethod(&fan_path, &BSTR::from("Fan_GetCurrentFanSpeed"), Default::default(), None, None, Some(&mut out), None).ok()? };
    let mut v = VARIANT::default();
    unsafe { out?.Get(w!("CurrentFanSpeed"), 0, &mut v, None, None).ok()? };
    u32::try_from(&v).ok().filter(|&r| r > 0)
}

fn lenovo_set_mode(svc: &IWbemServices, path: &BSTR, mode: i32) -> bool {
    let Some(in_obj) = spawn_method_in(svc, "LENOVO_GAMEZONE_DATA", w!("SetThermalMode")) else { return false };
    unsafe {
        let _ = in_obj.Put(w!("mode"), 0, &int_variant(mode), 0);
        let mut out = None;
        svc.ExecMethod(path, &BSTR::from("SetThermalMode"), Default::default(), None, Some(&in_obj), Some(&mut out), None).is_ok()
    }
}

fn exec_u32(svc: &IWbemServices, path: &BSTR, class_name: &str, method: &str, arg_name: PCWSTR, arg_val: i32, ret_name: PCWSTR) -> Option<u32> {
    let mut wide: Vec<u16> = method.encode_utf16().chain([0]).collect();
    let in_obj = spawn_method_in(svc, class_name, PCWSTR(wide.as_mut_ptr()))?;
    unsafe { in_obj.Put(arg_name, 0, &int_variant(arg_val), 0).ok()? };
    let mut out = None;
    unsafe { svc.ExecMethod(path, &BSTR::from(method), Default::default(), None, Some(&in_obj), Some(&mut out), None).ok()? };
    let mut v = VARIANT::default();
    unsafe { out?.Get(ret_name, 0, &mut v, None, None).ok()? };
    u32::try_from(&v).ok()
}
