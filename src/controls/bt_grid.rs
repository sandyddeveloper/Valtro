//! Bluetooth & Peripheral Battery Grid: discovers classic (`BTH`) + BLE (`BTHLE`) paired devices,
//! real PnP/HFP battery levels, and matching audio output switching.

use std::collections::HashMap;

use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows::Win32::Devices::Bluetooth::{
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BluetoothFindDeviceClose,
    BluetoothFindFirstDevice, BluetoothFindNextDevice,
};
use windows::Win32::Foundation::HANDLE;
use windows::core::HSTRING;

use super::audio::{Audio, Output};
use super::bluetooth::{address_text, aep_find, name_text};

const BATTERY_KEY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const CONTAINER_KEY: &str = "{8C7ED206-3F8A-4827-B3AB-AE9E1FAEFC6C} 2";
const AEP_CONNECTED: &str = "System.Devices.Aep.IsConnected";
const AEP_ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const AEP_BTHLE: &str = "System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\" AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtKind {
    Headphones,
    Speaker,
    Mouse,
    Keyboard,
    Gamepad,
    Watch,
    Other,
}

impl BtKind {
    pub fn glyph(self) -> char {
        match self {
            Self::Headphones => '\u{E7F6}',
            Self::Speaker => '\u{E7F5}',
            Self::Mouse => '\u{E962}',
            Self::Keyboard => '\u{E765}',
            Self::Gamepad => '\u{E7FC}',
            Self::Watch => '\u{E916}',
            Self::Other => '\u{E702}',
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BtPeripheral {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub audio: bool,
    pub battery: Option<u8>,
    pub kind: BtKind,
    pub audio_endpoint_id: Option<String>,
    pub is_default_audio: bool,
}

pub fn classify_device(cod: u32, name: &str) -> BtKind {
    let major = (cod >> 8) & 0x1F;
    let minor = (cod >> 2) & 0x3F;
    match major {
        0x04 => match minor {
            0x05 | 0x08..=0x0B => BtKind::Speaker,
            _ => BtKind::Headphones,
        },
        0x05 => match (cod >> 6) & 0x03 {
            0x02 => BtKind::Mouse,
            0x01 | 0x03 => BtKind::Keyboard,
            _ => match (cod >> 2) & 0x0F {
                0x01 | 0x02 => BtKind::Gamepad,
                _ => BtKind::Other,
            },
        },
        0x07 => BtKind::Watch,
        _ => classify_by_name(name),
    }
}

pub fn classify_by_name(name: &str) -> BtKind {
    let n = name.to_ascii_lowercase();
    if n.contains("mouse") || n.contains("mx master") || n.contains("mx any") || n.contains("trackball") {
        BtKind::Mouse
    } else if n.contains("keyboard") || n.contains("keychron") || n.contains("k380") {
        BtKind::Keyboard
    } else if n.contains("xbox") || n.contains("dualsense") || n.contains("controller") || n.contains("gamepad") {
        BtKind::Gamepad
    } else if n.contains("watch") || n.contains("band") {
        BtKind::Watch
    } else if n.contains("speaker") || n.contains("soundlink") || n.contains("jbl flip") || n.contains("homepod") {
        BtKind::Speaker
    } else if n.contains("buds") || n.contains("airpods") || n.contains("head") || n.contains("wh-") || n.contains("wf-") {
        BtKind::Headphones
    } else {
        BtKind::Other
    }
}

fn prop_u8(props: &windows::Foundation::Collections::IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<u8> {
    let v = props.Lookup(&HSTRING::from(key)).ok()?;
    let pv = windows::core::Interface::cast::<windows::Foundation::IPropertyValue>(&v).ok()?;
    let n = pv.GetUInt8().ok().map(u32::from)
        .or_else(|| pv.GetUInt32().ok())
        .or_else(|| pv.GetInt32().ok().and_then(|x| u32::try_from(x).ok()))?;
    u8::try_from(n).ok().filter(|&x| x <= 100)
}

fn prop_bool(props: &windows::Foundation::Collections::IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<bool> {
    let v = props.Lookup(&HSTRING::from(key)).ok()?;
    windows::core::Interface::cast::<windows::Foundation::IPropertyValue>(&v).ok()?.GetBoolean().ok()
}

fn prop_str(props: &windows::Foundation::Collections::IMapView<HSTRING, windows::core::IInspectable>, key: &str) -> Option<String> {
    let v = props.Lookup(&HSTRING::from(key)).ok()?;
    windows::core::Interface::cast::<windows::Foundation::IPropertyValue>(&v).ok()?.GetString().ok().map(|s| s.to_string_lossy())
}

/// Scans all `BTH*` PnP device nodes for real battery properties mapped by hex address & container ID.
fn scan_pnp_batteries() -> (HashMap<String, u8>, HashMap<String, u8>) {
    let mut by_hex = HashMap::new();
    let mut by_container = HashMap::new();
    let props = windows::Foundation::Collections::IIterable::<HSTRING>::from(vec![
        HSTRING::from(BATTERY_KEY),
        HSTRING::from(CONTAINER_KEY),
    ]);
    let Ok(op) = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from("System.Devices.DeviceInstanceId:~<\"BTH\""),
        &props,
        DeviceInformationKind::Device,
    ) else {
        return (by_hex, by_container);
    };
    let Ok(list) = op.join() else { return (by_hex, by_container) };
    for d in list {
        let Ok(p) = d.Properties() else { continue };
        let Some(pct) = prop_u8(&p, BATTERY_KEY) else { continue };
        if let Ok(id) = d.Id() {
            let s = id.to_string_lossy().to_ascii_lowercase();
            for part in s.split(['#', '&', '_']) {
                if part.len() == 12 && part.bytes().all(|b| b.is_ascii_hexdigit()) {
                    by_hex.entry(part.to_string()).or_insert(pct);
                }
            }
        }
        if let Some(cid) = prop_str(&p, CONTAINER_KEY) {
            by_container.entry(cid.to_ascii_lowercase()).or_insert(pct);
        }
    }
    (by_hex, by_container)
}

pub fn match_audio_output<'a>(name: &str, outputs: &'a [Output]) -> Option<&'a Output> {
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    outputs.iter().find(|o| o.name.to_ascii_lowercase().contains(&low))
}

/// Fast (<10ms) classic Bluetooth paired snapshot without slow WinRT PnP/AEP scans.
pub fn fast_snapshot() -> Vec<BtPeripheral> {
    build_classic_list(&HashMap::new())
}

fn build_classic_list(by_hex: &HashMap<String, u8>) -> Vec<BtPeripheral> {
    let outputs = Audio::new().map(|a| a.list_outputs()).unwrap_or_default();
    let base = super::bluetooth::devices();
    let mut cod_map = HashMap::new();
    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: true.into(),
        fReturnRemembered: true.into(),
        fReturnUnknown: false.into(),
        fReturnConnected: true.into(),
        fIssueInquiry: false.into(),
        cTimeoutMultiplier: 0,
        hRadio: HANDLE::default(),
    };
    let fresh = || BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let mut info = fresh();
    unsafe {
        if let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) {
            loop {
                cod_map.insert(address_text(info.Address.Anonymous.ullLong), (info.ulClassofDevice, name_text(&info.szName)));
                info = fresh();
                if BluetoothFindNextDevice(find, &mut info).is_err() { break; }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
    }
    let mut out: Vec<BtPeripheral> = base.into_iter().map(|d| {
        let hex: String = d.address.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_ascii_lowercase();
        let cod = cod_map.get(&d.address).map_or(0, |v| v.0);
        let kind = classify_device(cod, &d.name);
        let battery = if d.connected { by_hex.get(&hex).copied() } else { None };
        let matched = d.audio.then(|| match_audio_output(&d.name, &outputs)).flatten();
        BtPeripheral {
            id: d.address,
            name: d.name,
            connected: d.connected,
            audio: d.audio,
            battery,
            kind,
            audio_endpoint_id: matched.map(|m| m.id.clone()),
            is_default_audio: matched.is_some_and(|m| m.default),
        }
    }).collect();
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| b.battery.cmp(&a.battery)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Classic Bluetooth paired devices enriched with fast PnP HFP battery levels (~100ms).
pub fn classic_with_batteries() -> Vec<BtPeripheral> {
    let (by_hex, _) = scan_pnp_batteries();
    build_classic_list(&by_hex)
}

/// Polls classic Bluetooth + BLE paired peripherals with real battery bars and audio endpoint matching.
pub fn snapshot() -> Vec<BtPeripheral> {
    let (by_hex, by_cid) = scan_pnp_batteries();
    let mut out = build_classic_list(&by_hex);

    for d in aep_find(AEP_BTHLE, &[AEP_CONNECTED, AEP_ADDRESS, BATTERY_KEY, CONTAINER_KEY]) {
        let Ok(name_hs) = d.Name() else { continue };
        let name = name_hs.to_string_lossy();
        if name.trim().is_empty() { continue; }
        let Ok(props) = d.Properties() else { continue };
        let addr = prop_str(&props, AEP_ADDRESS).unwrap_or_default().to_ascii_lowercase();
        let hex: String = addr.chars().filter(char::is_ascii_hexdigit).collect();
        if !hex.is_empty() && out.iter().any(|x| x.id.chars().filter(char::is_ascii_hexdigit).collect::<String>().eq_ignore_ascii_case(&hex)) {
            continue;
        }
        let connected = prop_bool(&props, AEP_CONNECTED).unwrap_or(false);
        let cid = prop_str(&props, CONTAINER_KEY).map(|c| c.to_ascii_lowercase());
        let bat = if connected {
            prop_u8(&props, BATTERY_KEY)
                .or_else(|| (!hex.is_empty()).then(|| by_hex.get(&hex).copied()).flatten())
                .or_else(|| cid.as_deref().and_then(|c| by_cid.get(c).copied()))
        } else { None };
        let kind = classify_by_name(&name);
        out.push(BtPeripheral {
            id: if addr.is_empty() { name.clone() } else { addr },
            name,
            connected,
            audio: false,
            battery: bat,
            kind,
            audio_endpoint_id: None,
            is_default_audio: false,
        });
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| b.battery.cmp(&a.battery)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_class_and_name_classification_identifies_peripherals() {
        assert_eq!(classify_device(0x240418, "Sony WH-1000XM5"), BtKind::Headphones);
        assert_eq!(classify_device(0x200414, "JBL Charge"), BtKind::Speaker);
        assert_eq!(classify_device(0x002580, "MX Master 3S"), BtKind::Mouse);
        assert_eq!(classify_device(0x002540, "Keychron K3"), BtKind::Keyboard);
        assert_eq!(classify_by_name("Xbox Wireless Controller"), BtKind::Gamepad);
    }

    #[test]
    fn audio_endpoint_matching_prefers_named_bt_headset() {
        let outputs = vec![
            Output { id: "spk".into(), name: "Speakers (Realtek)".into(), default: true },
            Output { id: "buds".into(), name: "Headphones (Galaxy Buds2 Pro)".into(), default: false },
        ];
        assert_eq!(match_audio_output("Galaxy Buds2 Pro", &outputs).map(|o| o.id.as_str()), Some("buds"));
        assert_eq!(match_audio_output("MX Master", &outputs), None);
    }
}
