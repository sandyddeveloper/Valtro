//! Bluetooth Hands-Free Profile (HFP) awareness & quick settings bridge for mobile call audio.

use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::controls::bluetooth::{BtDevice, devices, set_connected};

/// Snapshot of Windows Bluetooth audio pairing/connection status for a mobile phone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BtPhoneStatus {
    pub paired: bool,
    pub connected: bool,
    pub hfp_audio: bool,
    pub name: String,
    pub address: String,
}

/// Matches Windows' paired Bluetooth device list against `phone_name`.
pub fn status_for(phone_name: &str) -> BtPhoneStatus {
    let list = devices();
    match_device(&list, phone_name).map_or_else(BtPhoneStatus::default, |d| BtPhoneStatus {
        paired: true,
        connected: d.connected,
        hfp_audio: d.audio,
        name: d.name.clone(),
        address: d.address.clone(),
    })
}

pub fn match_device<'a>(list: &'a [BtDevice], phone_name: &str) -> Option<&'a BtDevice> {
    let needle = phone_name.trim().to_ascii_lowercase();
    if !needle.is_empty()
        && let Some(exact) = list.iter().find(|d| d.name.to_ascii_lowercase() == needle)
    {
        return Some(exact);
    }
    if !needle.is_empty()
        && let Some(part) = list.iter().find(|d| {
            let n = d.name.to_ascii_lowercase();
            n.contains(&needle) || needle.contains(&n)
        })
    {
        return Some(part);
    }
    list.iter().find(|d| d.connected && d.audio)
}

/// Attempts a one-shot Bluetooth audio reconnect or falls back to Windows Bluetooth settings.
pub fn connect_or_open_settings(phone_name: &str) {
    let st = status_for(phone_name);
    if st.paired && !st.address.is_empty() && set_connected(&st.address, true).is_ok() {
        return;
    }
    open_bluetooth_settings();
}

/// Opens Windows Settings -> Bluetooth & devices so the user can pair HFP voice audio.
pub fn open_bluetooth_settings() {
    crate::controls::system::open("ms-settings:bluetooth");
}

/// Opens a local file with Windows' default associated application.
pub fn open_local_file(path: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::core::{HSTRING, w};
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    }
}
