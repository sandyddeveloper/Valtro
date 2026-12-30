//! macOS Wi-Fi & Bluetooth status (`networksetup` + `system_profiler`).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacBtDevice {
    pub name: String,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacRadios {
    pub wifi_ssid: String,
    pub bluetooth: Vec<MacBtDevice>,
}

pub fn parse_wifi_ssid(out: &str) -> String {
    out.split("Current Wi-Fi Network:")
        .nth(1)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Disconnected".into())
}

pub fn parse_bt_profiler(out: &str) -> Vec<MacBtDevice> {
    let mut devs = Vec::new();
    let mut in_connected = false;
    let mut cur_name: Option<String> = None;
    let mut cur_batt: Option<u8> = None;
    for line in out.lines() {
        let t = line.trim();
        if t.starts_with("Connected:") {
            in_connected = true;
            continue;
        }
        if t.starts_with("Not Connected:") {
            if let Some(name) = cur_name.take() {
                devs.push(MacBtDevice { name, connected: true, battery: cur_batt.take() });
            }
            in_connected = false;
            continue;
        }
        if !in_connected {
            continue;
        }
        if t.ends_with(':') && !t.contains("Address:") && !t.contains("Battery") {
            if let Some(name) = cur_name.take() {
                devs.push(MacBtDevice { name, connected: true, battery: cur_batt.take() });
            }
            cur_name = Some(t.trim_end_matches(':').to_string());
        } else if let Some(b) = t.strip_prefix("Battery Level:").or_else(|| t.strip_prefix("Case Battery Level:")) {
            cur_batt = b.trim().trim_end_matches('%').parse::<u8>().ok();
        }
    }
    if let Some(name) = cur_name {
        devs.push(MacBtDevice { name, connected: true, battery: cur_batt });
    }
    devs
}

#[cfg(target_os = "macos")]
pub fn poll_radios() -> MacRadios {
    let wifi = std::process::Command::new("networksetup")
        .args(["-getairportnetwork", "en0"])
        .output()
        .ok()
        .map(|o| parse_wifi_ssid(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| "Unknown".into());
    let bt = std::process::Command::new("system_profiler")
        .arg("SPBluetoothDataType")
        .output()
        .ok()
        .map(|o| parse_bt_profiler(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    MacRadios { wifi_ssid: wifi, bluetooth: bt }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wifi_and_bt_devices() {
        assert_eq!(parse_wifi_ssid("Current Wi-Fi Network: Office_5G\n"), "Office_5G");
        let bt = "Bluetooth:\n      Connected:\n          AirPods Pro:\n              Battery Level: 85%\n      Not Connected:\n";
        let list = parse_bt_profiler(bt);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "AirPods Pro");
        assert_eq!(list[0].battery, Some(85));
    }
}
