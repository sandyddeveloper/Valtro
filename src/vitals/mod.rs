//! Lightweight hardware vitals engine: FPS, system & RAM thermals, fan telemetry, and Cooldown.

pub mod actions;
pub mod card;
pub mod fan;
mod fan_sys;
pub mod fps;
mod fps_etw;
mod oem;
pub mod panel;
pub mod resolve;
pub mod sampler;
#[cfg(test)]
mod tests;
pub mod thermal;

use std::collections::VecDeque;
use std::sync::OnceLock;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_INFINITE, WbemLocator,
};
use windows::core::{BSTR, PCWSTR, w};

pub const VITALS_HISTORY: usize = 60;

/// Provenance of the active FPS readout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FpsSource {
    #[default]
    Compositor,
    AppEtw,
}

impl FpsSource {
    pub fn tag(self) -> &'static str {
        match self {
            FpsSource::Compositor => k!("Display"),
            FpsSource::AppEtw => k!("App"),
        }
    }
}

/// Hardware fan support discovered for this specific laptop model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FanSupport {
    Controllable { backend: String, count: usize },
    ReadOnly { backend: String, count: usize },
    Unsupported { model: String },
}

impl Default for FanSupport {
    fn default() -> Self {
        Self::Unsupported { model: "Windows PC".into() }
    }
}

impl FanSupport {
    pub fn is_supported(&self) -> bool {
        !matches!(self, Self::Unsupported { .. })
    }

    pub fn is_controllable(&self) -> bool {
        matches!(self, Self::Controllable { .. })
    }
}

/// Fan control mode requested by the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FanMode {
    #[default]
    Auto,
    Manual(u8),
}

/// One live telemetry reading pushed once per second when Vitals are active.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VitalsSample {
    pub fps: f32,
    pub fps_avg: f32,
    pub fps_low_1pct: f32,
    pub fps_source: FpsSource,
    pub fps_target_app: Option<String>,
    pub system_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub ram_temp_c: Option<f32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub throttling: bool,
    pub fan_rpm: Option<u32>,
    pub fan_pct: Option<u8>,
    pub fan_support: FanSupport,
    pub fan_mode: FanMode,
    pub cooling: bool,
    pub power_cooling: bool,
    pub cooldown_target_c: u32,
    pub model_name: String,
}

/// Fixed-capacity sparkline history compatible with `Painter::area_chart`.
#[derive(Clone, Debug, Default)]
pub struct Ring(VecDeque<f32>);

impl Ring {
    pub fn push(&mut self, v: f32) {
        if self.0.is_empty() {
            self.0.extend(std::iter::repeat_n(v, VITALS_HISTORY - 1));
        }
        if self.0.len() == VITALS_HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }

    pub fn points(&self, floor: f32) -> Vec<f32> {
        let peak = self.0.iter().copied().fold(floor, f32::max);
        if peak <= 0.0 {
            return vec![0.0; self.0.len()];
        }
        self.0.iter().map(|v| (v / peak).clamp(0.0, 1.0)).collect()
    }
}

/// Cached WMI laptop manufacturer & model name.
pub fn laptop_model() -> &'static str {
    static MODEL: OnceLock<String> = OnceLock::new();
    MODEL.get_or_init(|| probe_model().unwrap_or_else(|| "Windows PC".into()))
}

pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Opens a WMI `IWbemServices` connection to `ns` (for example `r"root\WMI"`).
pub(crate) fn connect_wmi(ns: &str) -> Option<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from(ns), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        let _ = CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
        Some(svc)
    }
}

/// Evaluates `query` and reads string property `prop` from the first result.
pub(crate) fn wmi_first_strings(ns: &str, query: &str, props: &[PCWSTR]) -> Option<Vec<String>> {
    let _com = ComGuard::init();
    let svc = connect_wmi(ns)?;
    unsafe {
        let it = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut row = [None];
        let mut got = 0u32;
        it.Next(WBEM_INFINITE, &mut row, &mut got).ok().ok()?;
        let obj = row[0].take()?;
        let mut out = Vec::with_capacity(props.len());
        for &p in props {
            let mut v = VARIANT::default();
            if obj.Get(p, 0, &mut v, None, None).is_ok() {
                out.push(v.to_string().trim().to_string());
            } else {
                out.push(String::new());
            }
        }
        Some(out)
    }
}

fn probe_model() -> Option<String> {
    let vals = wmi_first_strings(r"root\CIMV2", "SELECT Manufacturer, Model FROM Win32_ComputerSystem", &[w!("Manufacturer"), w!("Model")])?;
    let mfg = vals.first().map(|s| s.trim()).unwrap_or("");
    let mdl = vals.get(1).map(|s| s.trim()).unwrap_or("");
    let combined = format_model_name(mfg, mdl);
    (!combined.is_empty()).then_some(combined)
}

/// Formats Manufacturer + Model concisely without repeating OEM prefix.
    pub(crate) fn format_model_name(mfg: &str, mdl: &str) -> String {
    let (mfg, mdl) = (mfg.trim(), mdl.trim());
    if mdl.is_empty() {
        return mfg.to_string();
    }
    if mfg.is_empty() || mdl.to_ascii_lowercase().contains(&mfg.to_ascii_lowercase()) {
        return mdl.to_string();
    }
    format!("{mfg} {mdl}")
}
