//! Screen brightness: the built-in panel through WMI, external monitors
//! through DDC/CI. Both are best-effort; a PC with neither gets Unsupported.

mod ddc;
#[cfg(test)]
mod tests;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};
use windows::core::{BSTR, Result, w};

use ddc::{Ddc, MonitorKey, connected_monitors, ddc_screens};

/// The least time between two looks for a screen that stopped answering.
pub(super) const LOOK_AGAIN_SECS: u64 = 30;

/// A screen whose brightness can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The laptop's own panel, through WMI.
    BuiltIn,
    /// An external monitor that answers DDC/CI: the 1st, 2nd, ... one.
    External(usize),
}

/// The screens in the order the brightness card goes through them: the
/// built-in panel first.
pub fn screens(built_in: bool, externals: usize) -> Vec<Screen> {
    built_in.then_some(Screen::BuiltIn).into_iter().chain((0..externals).map(Screen::External)).collect()
}

/// The next screen after `now` (the first when `now` is gone).
pub fn next_screen(all: &[Screen], now: Option<Screen>) -> Option<Screen> {
    let at = now.and_then(|n| all.iter().position(|s| *s == n));
    match at {
        Some(i) => all.get((i + 1) % all.len()).copied(),
        None => all.first().copied(),
    }
}

pub struct Display {
    wmi: Option<IWbemServices>,
    built_in: bool,
    /// External monitors that answered DDC/CI when last looked for.
    ddc: Vec<Ddc>,
    /// The screen the slider changes; only that one (#36).
    chosen: Option<Screen>,
    /// The monitors there were when last looked for (handles and device IDs).
    monitors: Vec<MonitorKey>,
    /// When the chosen screen last failed to answer and was looked for again.
    looked: Option<std::time::Instant>,
}

impl Display {
    pub fn new() -> Display {
        let wmi = connect().ok();
        let mut d = Display { wmi, built_in: false, ddc: Vec::new(), chosen: None, monitors: Vec::new(), looked: None };
        d.find_screens();
        d
    }

    /// Looks again for the screens whose brightness can change. It talks to
    /// each external monitor, which is slow: only at the start, when a
    /// monitor comes or goes, and when the user switches screens.
    fn find_screens(&mut self) {
        self.built_in = self.wmi.as_ref().is_some_and(|s| wmi_brightness(s).is_ok());
        let list = connected_monitors();
        self.ddc = ddc_screens(&list);
        self.monitors = list.into_iter().map(|(_, k)| k).collect();
        let all = self.screens();
        if self.chosen.is_none_or(|c| !all.contains(&c)) {
            self.chosen = all.first().copied();
        }
    }

    /// A monitor was plugged in, out or swapped: look again.
    pub fn follow_monitors(&mut self) {
        let now: Vec<MonitorKey> = connected_monitors().into_iter().map(|(_, k)| k).collect();
        if now != self.monitors {
            self.find_screens();
        }
    }

    /// The chosen screen didn't answer (its handle can go stale over sleep):
    /// looks for the screens again, at most every half minute, and reads
    /// the brightness again.
    pub fn look_again(&mut self) -> Option<f32> {
        let now = std::time::Instant::now();
        if !should_look_again(self.chosen, self.looked, now) {
            return None;
        }
        self.looked = Some(now);
        self.find_screens();
        self.brightness()
    }

    pub fn screens(&self) -> Vec<Screen> {
        screens(self.built_in, self.ddc.len())
    }

    pub fn chosen(&self) -> Option<Screen> {
        self.chosen
    }

    /// The slider goes on to the next screen.
    pub fn switch_screen(&mut self) {
        self.find_screens();
        self.chosen = next_screen(&self.screens(), self.chosen);
    }

    /// The chosen screen's brightness, 0..=1.
    pub fn brightness(&self) -> Option<f32> {
        match self.chosen? {
            Screen::BuiltIn => self.wmi.as_ref().and_then(|s| wmi_brightness(s).ok()).map(|v| f32::from(v) / 100.0),
            Screen::External(i) => self.ddc.get(i)?.get(),
        }
    }

    /// Changes the chosen screen only.
    pub fn set_brightness(&self, v: f32) -> bool {
        let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
        match self.chosen {
            Some(Screen::BuiltIn) => self.wmi.as_ref().is_some_and(|s| wmi_set(s, pct).is_ok()),
            Some(Screen::External(i)) => self.ddc.get(i).is_some_and(|m| m.set(v)),
            None => false,
        }
    }
}

/// Only re-probe when a previously working screen stopped answering (e.g.
/// stale handle after sleep), not when no screen supported brightness at all.
pub(super) fn should_look_again(chosen: Option<Screen>, looked: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    chosen.is_some() && looked.is_none_or(|t| now.saturating_duration_since(t) >= std::time::Duration::from_secs(LOOK_AGAIN_SECS))
}

fn connect() -> Result<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = loc.ConnectServer(&BSTR::from(r"root\wmi"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
        CoSetProxyBlanket(&svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(svc)
    }
}

fn first(svc: &IWbemServices, query: &str) -> Result<IWbemClassObject> {
    unsafe {
        let it = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let mut row = [None];
        let mut got = 0u32;
        it.Next(WBEM_INFINITE, &mut row, &mut got).ok()?;
        row[0].take().ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
    }
}

fn wmi_brightness(svc: &IWbemServices) -> Result<u8> {
    let obj = first(svc, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    let mut v = VARIANT::default();
    unsafe { obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None)? };
    u32::try_from(&v).map(|x| x.min(100) as u8)
}

/// A VT_I4 variant (WMI coerces it to the property's integer type).
fn int_variant(v: i32) -> VARIANT {
    let inner = VARIANT_0_0 { vt: VT_I4, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { lVal: v } };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(inner) } }
}

fn wmi_set(svc: &IWbemServices, pct: u8) -> Result<()> {
    unsafe {
        let inst = first(svc, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
        let mut path = VARIANT::default();
        inst.Get(w!("__PATH"), 0, &mut path, None, None)?;
        let path = BSTR::try_from(&path)?;
        let mut class = None;
        svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None)?;
        let class = class.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        let mut def = None;
        class.GetMethod(w!("WmiSetBrightness"), 0, &mut def, std::ptr::null_mut())?;
        let def = def.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        let args = def.SpawnInstance(0)?;
        args.Put(w!("Timeout"), 0, &int_variant(0), 0)?;
        args.Put(w!("Brightness"), 0, &int_variant(i32::from(pct)), 0)?;
        svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &args, None, None)
    }
}
