//! Linux Wi-Fi (`nmcli`) & Bluetooth (`bluetoothctl`) status.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinuxRadios {
    pub wifi_ssid: String,
    pub bt_devices: Vec<String>,
}

pub fn parse_nmcli_wifi(out: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix("yes:"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Disconnected")
        .to_string()
}

#[cfg(target_os = "linux")]
pub fn poll_radios() -> LinuxRadios {
    let wifi_ssid = std::process::Command::new("nmcli")
        .args(["-t", "-f", "ACTIVE,SSID", "dev", "wifi"])
        .output()
        .ok()
        .map(|o| parse_nmcli_wifi(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| "Unknown".into());
    let bt_devices = std::process::Command::new("bluetoothctl")
        .args(["devices", "Connected"])
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.splitn(3, ' ').nth(2).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    LinuxRadios { wifi_ssid, bt_devices }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nmcli_active_ssid() {
        assert_eq!(parse_nmcli_wifi("no:Guest\nyes:HomeFiber\n"), "HomeFiber");
    }
}
