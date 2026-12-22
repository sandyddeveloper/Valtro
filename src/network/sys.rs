//! Real Windows Network Interface telemetry: active Wi-Fi/Ethernet throughput,
//! Local IPv4/IPv6 + Gateway via `GetAdaptersAddresses`, Public IP/ISP ("findmyip"),
//! and silent `DnsFlushResolverCache`.

use std::ffi::c_void;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GAA_FLAG_INCLUDE_GATEWAYS, GetAdaptersAddresses, GetIfTable2,
    IP_ADAPTER_ADDRESSES_LH, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};

use crate::controls::wifi::Wifi;
use crate::net::Net;

#[link(name = "dnsapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn DnsFlushResolverCache() -> i32;
}

/// Active adapter byte counters (`(alias, is_wifi, rx_octets, tx_octets, link_bps)`).
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterCounters {
    pub alias: String,
    pub is_wifi: bool,
    pub in_octets: u64,
    pub out_octets: u64,
    pub link_bps: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalIpInfo {
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub gateway: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PublicIpInfo {
    pub ip: String,
    pub isp_location: String,
}

/// Enumerates hardware interfaces currently up, Wi-Fi and active Ethernet first.
pub fn active_adapters() -> Vec<AdapterCounters> {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    const LOOPBACK: u32 = 24;
    const IEEE80211: u32 = 71;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    if unsafe { GetIfTable2(&mut table) }.is_err() || table.is_null() {
        return Vec::new();
    }
    let out = unsafe {
        let t = &*table;
        std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize)
            .iter()
            .filter(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                r.Type != LOOPBACK && r.OperStatus == IfOperStatusUp && f & HARDWARE != 0 && f & FILTER == 0
            })
            .map(|r| {
                let len = r.Alias.iter().position(|c| *c == 0).unwrap_or(r.Alias.len());
                AdapterCounters {
                    alias: String::from_utf16_lossy(&r.Alias[..len]),
                    is_wifi: r.Type == IEEE80211,
                    in_octets: r.InOctets,
                    out_octets: r.OutOctets,
                    link_bps: r.ReceiveLinkSpeed.max(r.TransmitLinkSpeed),
                }
            })
            .collect::<Vec<_>>()
    };
    unsafe { FreeMibTable(table as *const c_void) };
    out
}

/// Reads Local IPv4, IPv6, and Default Gateway across active adapters with a gateway preferred.
pub fn local_ip_info() -> LocalIpInfo {
    let mut size = 16_384u32;
    let mut buf = vec![0u8; size as usize];
    let flags = GAA_FLAG_INCLUDE_GATEWAYS;
    let mut r = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr().cast()), &mut size) };
    if r == ERROR_BUFFER_OVERFLOW.0 {
        buf.resize(size as usize, 0);
        r = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr().cast()), &mut size) };
    }
    if r != 0 {
        return LocalIpInfo::default();
    }
    let mut info = LocalIpInfo::default();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    unsafe {
        while !cur.is_null() {
            let a = &*cur;
            if a.OperStatus == IfOperStatusUp && a.IfType != 24 {
                let has_gw = !a.FirstGatewayAddress.is_null();
                if has_gw || info.ipv4.is_none() {
                    let mut uni = a.FirstUnicastAddress;
                    while !uni.is_null() {
                        let u = &*uni;
                        let sa = u.Address.lpSockaddr;
                        if !sa.is_null() {
                            match (*sa).sa_family {
                                AF_INET if (has_gw || info.ipv4.is_none()) => {
                                    let sin = &*sa.cast::<SOCKADDR_IN>();
                                    let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr));
                                    if !ip.is_loopback() && !ip.is_link_local() {
                                        info.ipv4 = Some(ip.to_string());
                                    }
                                }
                                AF_INET6 if info.ipv6.is_none() => {
                                    let sin6 = &*sa.cast::<SOCKADDR_IN6>();
                                    let ip = Ipv6Addr::from(sin6.sin6_addr.u.Byte);
                                    if !ip.is_loopback() && (ip.segments()[0] & 0xffc0) != 0xfe80 {
                                        info.ipv6 = Some(ip.to_string());
                                    }
                                }
                                _ => {}
                            }
                        }
                        uni = u.Next;
                    }
                    let mut gw = a.FirstGatewayAddress;
                    while !gw.is_null() && info.gateway.is_none() {
                        let g = &*gw;
                        if !g.Address.lpSockaddr.is_null() && (*g.Address.lpSockaddr).sa_family == AF_INET {
                            let sin = &*g.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                            info.gateway = Some(Ipv4Addr::from(u32::from_be(sin.sin_addr.S_un.S_addr)).to_string());
                        }
                        gw = g.Next;
                    }
                }
            }
            cur = a.Next;
        }
    }
    info
}

/// Fetches current Public IP + City/ISP via keyless endpoints (`ipinfo.io` -> `api64.ipify.org` fallback).
pub fn fetch_public_ip() -> Option<PublicIpInfo> {
    let net = Net::new().ok()?;
    if let Ok(Some(j)) = net.json("https://ipinfo.io/json")
        && let Some(ip) = j.get("ip").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
    {
        let parts: Vec<&str> = ["city", "country", "org"]
            .into_iter()
            .filter_map(|k| j.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()))
            .collect();
        return Some(PublicIpInfo { ip: ip.into(), isp_location: parts.join(" · ") });
    }
    let j = net.json("https://api64.ipify.org?format=json").ok()??;
    let ip = j.get("ip").and_then(|v| v.as_str())?;
    Some(PublicIpInfo { ip: ip.into(), isp_location: String::new() })
}

pub fn flush_dns_cache() -> bool {
    unsafe { DnsFlushResolverCache() != 0 }
}

pub fn wifi_signal() -> Option<(String, u8, i32, u32)> {
    let w = Wifi::open()?;
    w.signal_info().map(|(ssid, _, q, rssi, rate, _)| (ssid, q, rssi, rate))
}

pub fn reconnect_wifi() -> Result<(), String> {
    let w = Wifi::open().ok_or_else(|| crate::i18n::tr("Wi-Fi is not available").to_string())?;
    w.reconnect_current()
}

pub fn format_bps(bps: u64) -> String {
    let mbps = bps as f64 / 1_000_000.0;
    if mbps >= 100.0 {
        format!("{mbps:.0} Mbps")
    } else if mbps >= 1.0 {
        format!("{mbps:.1} Mbps")
    } else if bps >= 1000 {
        format!("{} Kbps", bps / 1000)
    } else {
        "0 Kbps".into()
    }
}

pub fn format_link(bps: u64) -> String {
    if bps >= 1_000_000_000 {
        format!("{:.1} Gbps", bps as f64 / 1_000_000_000.0)
    } else {
        format!("{} Mbps", bps / 1_000_000)
    }
}

static PUBLIC_CACHE: OnceLock<std::sync::Mutex<Option<PublicIpInfo>>> = OnceLock::new();

pub fn cached_public_ip() -> Option<PublicIpInfo> {
    PUBLIC_CACHE.get_or_init(Default::default).lock().ok().and_then(|g| g.clone())
}

pub fn store_public_ip(v: PublicIpInfo) {
    if let Ok(mut g) = PUBLIC_CACHE.get_or_init(Default::default).lock() {
        *g = Some(v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_formatting_scales_cleanly() {
        assert_eq!(format_bps(0), "0 Kbps");
        assert_eq!(format_bps(450_000), "450 Kbps");
        assert_eq!(format_bps(12_500_000), "12.5 Mbps");
        assert_eq!(format_link(1_000_000_000), "1.0 Gbps");
    }

    #[test]
    #[ignore = "reads live Windows network adapters and Local IP"]
    fn live_adapters_and_local_ip_read_cleanly() {
        let a = active_adapters();
        let l = local_ip_info();
        println!("adapters={:?} local={:?} wifi={:?}", a, l, wifi_signal());
        assert!(l.ipv4.is_some());
    }
}
