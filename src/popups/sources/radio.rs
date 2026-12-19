//! Bluetooth device connection watchers and Wi-Fi network change watchers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationUpdate, DeviceWatcher};
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
use windows::core::{HSTRING, IInspectable, Interface, Result};

use crate::events::{AppEvent, EventSender};

const BATTERY_KEY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

/// Watches Classic and Low-Energy Bluetooth device connections and disconnections.
pub struct BluetoothWatch {
    watchers: Vec<DeviceWatcher>,
}

impl BluetoothWatch {
    pub fn new(tx: EventSender) -> Result<Self> {
        let selectors = [
            BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?,
            BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?,
        ];
        let mut watchers = Vec::new();
        for sel in selectors {
            let props: windows::Foundation::Collections::IIterable<HSTRING> = vec![HSTRING::from(BATTERY_KEY)].into();
            let w = DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(&sel, &props)?;
            let ready = Arc::new(AtomicBool::new(false));
            let names: Arc<Mutex<HashMap<String, String>>> = Arc::default();
            let r = ready.clone();
            w.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
                r.store(true, Ordering::Relaxed);
                Ok(())
            }))?;
            let (added_tx, known) = (tx.clone(), names.clone());
            let (gone_tx, gone_ready) = (tx.clone(), ready.clone());
            w.Added(&TypedEventHandler::new(move |_, info: windows::core::Ref<DeviceInformation>| {
                let Some(info) = info.as_ref() else { return Ok(()) };
                let name = info.Name().map(|n| n.to_string_lossy()).unwrap_or_default();
                if name.is_empty() {
                    return Ok(());
                }
                if let (Ok(id), Ok(mut m)) = (info.Id(), known.lock()) {
                    m.insert(id.to_string_lossy(), name.clone());
                }
                if ready.load(Ordering::Relaxed) {
                    added_tx.send(AppEvent::BluetoothConnected { name, battery: read_battery(info) });
                }
                Ok(())
            }))?;
            w.Removed(&TypedEventHandler::new(move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
                let Some(id) = update.as_ref().and_then(|u| u.Id().ok()) else { return Ok(()) };
                let name = names.lock().ok().and_then(|mut m| m.remove(&id.to_string_lossy()));
                if let Some(name) = name.filter(|_| gone_ready.load(Ordering::Relaxed)) {
                    gone_tx.send(AppEvent::BluetoothDisconnected { name });
                }
                Ok(())
            }))?;
            w.Start()?;
            watchers.push(w);
        }
        Ok(BluetoothWatch { watchers })
    }
}

fn read_battery(info: &DeviceInformation) -> Option<u8> {
    let v: IInspectable = info.Properties().ok()?.Lookup(&HSTRING::from(BATTERY_KEY)).ok()?;
    let r: IReference<u8> = v.cast().ok()?;
    r.Value().ok()
}

impl Drop for BluetoothWatch {
    fn drop(&mut self) {
        for w in &self.watchers {
            let _ = w.Stop();
        }
    }
}

pub fn wifi_change(before: Option<&str>, now: Option<&str>) -> Option<(String, bool)> {
    match (before, now) {
        (a, Some(b)) if a != Some(b) => Some((b.to_string(), true)),
        (Some(a), None) => Some((a.to_string(), false)),
        _ => None,
    }
}

pub fn wifi_step(last: &mut Option<Option<String>>, now: Option<Option<String>>) -> Option<(String, bool)> {
    let now = now?;
    let Some(before) = last.replace(now.clone()) else { return None };
    wifi_change(before.as_deref(), now.as_deref())
}

pub fn wifi_reading(joined: bool, name: Option<String>, unnamed: &str) -> Option<String> {
    joined.then(|| name.filter(|s| !s.is_empty()).unwrap_or_else(|| unnamed.to_string()))
}

fn wifi_now() -> Option<Option<String>> {
    let wifi = crate::controls::wifi::Wifi::open()?;
    let joined = wifi.joined();
    let name = if joined { wifi.joined_name() } else { None };
    Some(wifi_reading(joined, name, crate::i18n::tr("Wi-Fi")))
}

/// Watches Wi-Fi network joins and disconnects via `NetworkInformation`.
pub struct WifiWatch {
    token: i64,
}

impl WifiWatch {
    pub fn new(tx: EventSender) -> Result<Self> {
        let last: Arc<Mutex<Option<Option<String>>>> = Arc::default();
        let first = last.clone();
        crate::net::spawn("wifi-watch", move || {
            if let Ok(mut l) = first.lock() {
                wifi_step(&mut l, wifi_now());
            }
        });
        let handler = NetworkStatusChangedEventHandler::new(move |_| {
            if let Ok(mut l) = last.lock()
                && let Some((name, connected)) = wifi_step(&mut l, wifi_now())
            {
                tx.send(AppEvent::WifiChanged { name, connected });
            }
            Ok(())
        });
        Ok(WifiWatch { token: NetworkInformation::NetworkStatusChanged(&handler)? })
    }
}

impl Drop for WifiWatch {
    fn drop(&mut self) {
        let _ = NetworkInformation::RemoveNetworkStatusChanged(self.token);
    }
}

#[cfg(test)]
mod wifi_tests {
    use super::*;

    #[test]
    fn joining_leaving_or_switching_networks_is_news() {
        assert_eq!(wifi_change(None, Some("Home")), Some(("Home".to_string(), true)));
        assert_eq!(wifi_change(Some("Home"), None), Some(("Home".to_string(), false)));
        assert_eq!(wifi_change(Some("Home"), Some("Cafe")), Some(("Cafe".to_string(), true)));
    }

    #[test]
    fn an_unknown_reading_changes_nothing_and_the_first_is_only_noted() {
        let home = || Some("Home".to_string());
        let mut last: Option<Option<String>> = None;
        assert_eq!(wifi_step(&mut last, Some(home())), None);
        assert_eq!(wifi_step(&mut last, None), None);
        assert_eq!(last, Some(home()));
        assert_eq!(wifi_step(&mut last, Some(None)), Some(("Home".to_string(), false)));
    }

    #[test]
    fn the_same_network_again_and_unnamed_networks() {
        assert_eq!(wifi_change(Some("Home"), Some("Home")), None);
        assert_eq!(wifi_change(None, None), None);
        assert_eq!(wifi_reading(false, None, "Wi-Fi"), None);
        assert_eq!(wifi_reading(true, Some("Home".into()), "Wi-Fi"), Some("Home".to_string()));
        assert_eq!(wifi_reading(true, None, "Wi-Fi"), Some("Wi-Fi".to_string()));
        assert_eq!(wifi_reading(true, Some(String::new()), "Wi-Fi"), Some("Wi-Fi".to_string()));
    }

    #[test]
    #[ignore = "reads this PC's Wi-Fi; prints yes/no only"]
    fn live_wifi_is_read_from_the_adapter() {
        let Some(w) = crate::controls::wifi::Wifi::open() else { return println!("adapter no") };
        println!("adapter yes joined {} named {} list {}", w.joined(), w.joined_name().is_some(), w.networks().is_ok());
    }
}
