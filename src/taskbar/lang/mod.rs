//! The keyboard language on the dock (#21). It shows only when there is
//! more than one to switch between; a click lists them to pick from.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SISO639LANGNAME2, LOCALE_SISO3166CTRYNAME, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::System::SystemServices::LOCALE_NAME_MAX_LENGTH;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_KEYBOARDLAYOUT,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, Result};

use crate::log;

/// What the dock shows: the language over its region, as Windows' taskbar does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LangLabel {
    /// Three letters, such as "ENG".
    pub lang: String,
    /// Two letters, such as "IN"; empty when Windows gives none.
    pub region: String,
}

/// One installed keyboard layout, as the language menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub hkl: isize,
    /// Its language in the user's words, such as "English (India)".
    pub name: String,
}

/// The menu's lines: (layout, name, whether it is the one in use).
pub fn rows(all: &[Layout], current: isize) -> Vec<(isize, String, bool)> {
    all.iter().map(|l| (l.hkl, l.name.clone(), l.hkl == current)).collect()
}

/// The dock's label for a language's three letters and region's two.
pub fn label(lang: &str, region: &str) -> Option<LangLabel> {
    let lang = lang.trim().to_uppercase();
    (!lang.is_empty()).then(|| LangLabel { lang, region: region.trim().to_uppercase() })
}

/// Shown when switched on and there is another layout to switch to.
pub fn worth_showing(on: bool, layouts: usize) -> bool {
    on && layouts > 1
}

/// How many keyboard layouts are installed.
pub fn layouts() -> usize {
    installed_hkls().len()
}

/// Windows can repeat a handle (#237). Its low word alone identifies only the language.
fn dedupe_hkls(mut hkls: Vec<isize>) -> Vec<isize> {
    let mut seen = HashSet::new();
    hkls.retain(|hkl| seen.insert(*hkl));
    hkls
}

fn installed_hkls() -> Vec<isize> {
    // SAFETY: size the buffer for the full list, including repeats.
    let count = unsafe { GetKeyboardLayoutList(None) }.max(0) as usize;
    let mut all = vec![HKL::default(); count];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut all)) }.max(0) as usize;
    all.truncate(n);
    dedupe_hkls(all.into_iter().map(|h| h.0 as isize).collect())
}

/// The layout typed in the window in front (all windows by default).
pub fn current_hkl() -> isize {
    // SAFETY: plain queries.
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)).0 as isize }
}

/// The language typed in the window in front.
pub fn current() -> Option<LangLabel> {
    label(&locale_info(current_hkl(), LOCALE_SISO639LANGNAME2)?, &locale_info(current_hkl(), LOCALE_SISO3166CTRYNAME).unwrap_or_default())
}

/// Every installed layout, in Windows' order.
pub fn installed() -> Vec<Layout> {
    let rows = installed_hkls()
        .into_iter()
        .map(|hkl| (hkl, locale_info(hkl, LOCALE_SLOCALIZEDDISPLAYNAME).unwrap_or_else(|| format!("{:04X}", hkl & 0xFFFF))))
        .collect();
    distinct(rows, keyboard_name)
}

/// The layouts with their names; layouts sharing a language name also say
/// their keyboard (`keyboard`), as Windows' own switcher does (#60).
fn distinct(mut rows: Vec<(isize, String)>, keyboard: impl Fn(isize) -> Option<String>) -> Vec<Layout> {
    let mut seen = HashSet::new();
    rows.retain(|(hkl, _)| seen.insert(*hkl));

    let shared = shared_names(&rows);
    for ((hkl, name), shared) in rows.iter_mut().zip(shared) {
        if shared && let Some(k) = keyboard(*hkl) {
            *name = format!("{name} \u{b7} {k}");
        }
    }

    // Keyboard names can be missing or the same for different layouts.
    let collisions = shared_names(&rows);
    rows.into_iter()
        .zip(collisions)
        .map(|((hkl, name), collides)| {
            let name = if collides {
                format!("{name} \u{b7} {:04X}", (hkl as usize >> 16) & 0xFFFF)
            } else {
                name
            };
            Layout { hkl, name }
        })
        .collect()
}

/// Check all names before changing any of them.
fn shared_names(rows: &[(isize, String)]) -> Vec<bool> {
    rows.iter().map(|(hkl, name)| rows.iter().any(|(other, n)| other != hkl && n == name)).collect()
}

/// Where a layout's keyboard is described, under Windows' keyboard layouts.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Klid {
    /// Its key's name, such as "0000040C".
    Key(String),
    /// A variant (Dvorak and such): the key whose "Layout Id" is this.
    LayoutId(u16),
}

/// Where layout `hkl`'s keyboard is described: its high word names it.
fn klid_of(hkl: isize) -> Klid {
    let hkl = hkl as usize & 0xFFFF_FFFF;
    let high = (hkl >> 16) as u16;
    match high & 0xF000 {
        0xF000 => Klid::LayoutId(high & 0x0FFF),
        // An input method is named by the whole handle.
        0xE000 => Klid::Key(format!("{hkl:08X}")),
        _ => Klid::Key(format!("{high:08X}")),
    }
}

const LAYOUTS_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts";

/// A text value under the local machine's registry.
fn reg_text(path: &str, value: &str) -> Option<String> {
    let mut buf = [0u16; 260];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: the buffer outlives the call, and `len` is its size in bytes.
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), &HSTRING::from(value), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }
        .ok()
        .ok()?;
    let n = (len as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

/// The key under Windows' keyboard layouts whose "Layout Id" is `id`.
fn key_with_layout_id(id: u16) -> Option<String> {
    let mut key = HKEY::default();
    // SAFETY: the key is closed below; the name buffer outlives each call.
    unsafe {
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(LAYOUTS_KEY), None, KEY_READ, &mut key).ok().ok()?;
        let mut found = None;
        for i in 0.. {
            let mut name = [0u16; 64];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            let sub = String::from_utf16_lossy(&name[..len as usize]);
            if reg_text(&format!("{LAYOUTS_KEY}\\{sub}"), "Layout Id").and_then(|v| u16::from_str_radix(v.trim(), 16).ok()) == Some(id) {
                found = Some(sub);
                break;
            }
        }
        let _ = RegCloseKey(key);
        found
    }
}

/// A "@file,-id" text in the user's language.
fn indirect(text: &str) -> Option<String> {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer outlives the call.
    unsafe { SHLoadIndirectString(&HSTRING::from(text), &mut buf, None) }.ok()?;
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

/// The keyboard of layout `hkl` in the user's words, such as "French".
fn keyboard_name(hkl: isize) -> Option<String> {
    let key = match klid_of(hkl) {
        Klid::Key(k) => k,
        Klid::LayoutId(id) => key_with_layout_id(id)?,
    };
    let path = format!("{LAYOUTS_KEY}\\{key}");
    reg_text(&path, "Layout Display Name").and_then(|t| indirect(&t)).or_else(|| reg_text(&path, "Layout Text"))
}

/// Types with `hkl` from now on, in every app as Windows' own language
/// switcher does (#37). Only asking `window`, the app in front, did nothing
/// once our menu had taken the focus: Windows ignores the request from an
/// app in the background. It is asked too, for the setting that gives each
/// app its own language.
pub fn switch_to(window: isize, hkl: isize) {
    if let Err(e) = switch_session(hkl) {
        log::debug(&format!("lang: session switch failed: {e}"));
    }
    // SAFETY: posting to a window that may be gone only fails.
    unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(hkl));
    }
}

/// The language of layout `hkl`: its low word.
fn lang_id(hkl: isize) -> u16 {
    (hkl & 0xFFFF) as u16
}

/// Switches the whole session to `hkl` through the text services.
fn switch_session(hkl: isize) -> Result<()> {
    let none = GUID::zeroed();
    // SAFETY: COM is set up on this (the UI) thread; the GUIDs outlive the call.
    unsafe {
        let mgr: ITfInputProcessorProfileMgr = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        mgr.ActivateProfile(TF_PROFILETYPE_KEYBOARDLAYOUT, lang_id(hkl), &none, &none, HKL(hkl as *mut _), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE)
    }
}

/// Something about a layout's language, from Windows' locale data.
fn locale_info(hkl: isize, what: u32) -> Option<String> {
    let lang_id = (hkl as usize & 0xFFFF) as u32;
    let mut name = [0u16; LOCALE_NAME_MAX_LENGTH as usize];
    // SAFETY: the buffers outlive the calls.
    unsafe {
        if LCIDToLocaleName(lang_id, Some(&mut name), 0) == 0 {
            return None;
        }
        let mut buf = [0u16; 128];
        let n = GetLocaleInfoEx(PCWSTR(name.as_ptr()), what, Some(&mut buf));
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }
}
