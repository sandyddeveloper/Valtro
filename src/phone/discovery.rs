//! Same-Wi-Fi UDP discovery listener & local LAN IPv4 address detection.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::phone::DEFAULT_DISC_PORT;
use crate::log;

const DISCOVER_MAGIC: &str = "PERCH_DISCOVER_V1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub proto: u8,
    pub pc_id: String,
    pub pc_name: String,
    pub ip: String,
    pub ctrl_port: u16,
    pub file_port: u16,
    pub pairing: bool,
}

/// Resolves this PC's active LAN IPv4 address without sending network traffic.
pub fn local_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        && sock.connect("1.1.1.1:80").is_ok()
        && let Ok(SocketAddr::V4(v4)) = sock.local_addr()
        && !v4.ip().is_loopback()
    {
        return v4.ip().to_string();
    }
    "127.0.0.1".into()
}

/// Resolves the Windows computer name cleanly from environment or default.
pub fn pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PixelPerch-PC".into())
}

/// Serves UDP discovery probes (`PERCH_DISCOVER_V1`) on port 41820 until `stop` is raised.
pub fn run_responder(stop: Arc<AtomicBool>, info: impl Fn() -> DiscoveryBeacon + Send + 'static) {
    let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DEFAULT_DISC_PORT)) else {
        log::debug("phone discovery: UDP 41820 unavailable");
        return;
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
    let mut buf = [0u8; 512];
    while !stop.load(Ordering::Relaxed) {
        if let Ok((n, peer)) = sock.recv_from(&mut buf)
            && let Ok(msg) = std::str::from_utf8(&buf[..n])
            && msg.trim().starts_with(DISCOVER_MAGIC)
            && let Ok(payload) = serde_json::to_vec(&info())
        {
            let _ = sock.send_to(&payload, peer);
        }
    }
}

/// Sends a one-shot LAN broadcast announcing pairing readiness on port 41820.
pub fn broadcast_presence(beacon: &DiscoveryBeacon) {
    let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return };
    let _ = sock.set_broadcast(true);
    if let Ok(payload) = serde_json::to_vec(beacon) {
        let _ = sock.send_to(&payload, SocketAddrV4::new(Ipv4Addr::BROADCAST, DEFAULT_DISC_PORT));
    }
}
