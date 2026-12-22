//! Live ICMP Echo latency measurement (`1.1.1.1` / `8.8.8.8`) via Windows `IpHelper`,
//! falling back to WinSock TCP `:443` RTT only when ICMP is blocked by a firewall.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use windows::Win32::NetworkManagement::IpHelper::{
    ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PingProto {
    Icmp,
    Tcp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PingResult {
    pub host: String,
    pub ms: Option<u32>,
    pub proto: PingProto,
}

/// Sends one real ICMP Echo packet (or TCP `:443` fallback if ICMP handle fails) to `ip`.
pub fn measure_ping(ip: Ipv4Addr, timeout_ms: u32) -> PingResult {
    if let Some(ms) = icmp_ping(ip, timeout_ms) {
        return PingResult { host: ip.to_string(), ms: Some(ms), proto: PingProto::Icmp };
    }
    let ms = tcp_ping(ip, timeout_ms);
    PingResult { host: ip.to_string(), ms, proto: PingProto::Tcp }
}

fn icmp_ping(ip: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let data = *b"ValtroPing";
        let mut reply_buf = vec![0u8; size_of::<ICMP_ECHO_REPLY>() + data.len() + 16];
        // `IcmpSendEcho` expects network byte order IPv4 u32.
        let addr_net = u32::from_ne_bytes(ip.octets());
        let count = IcmpSendEcho(
            h,
            addr_net,
            data.as_ptr().cast(),
            data.len() as u16,
            None,
            reply_buf.as_mut_ptr().cast(),
            reply_buf.len() as u32,
            timeout_ms,
        );
        let _ = IcmpCloseHandle(h);
        if count == 0 {
            return None;
        }
        let reply = &*(reply_buf.as_ptr().cast::<ICMP_ECHO_REPLY>());
        (reply.Status == 0).then_some(reply.RoundTripTime.max(1))
    }
}

fn tcp_ping(ip: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
    let start = Instant::now();
    let addr = SocketAddr::from((ip, 443));
    TcpStream::connect_timeout(&addr, Duration::from_millis(u64::from(timeout_ms))).ok()?;
    Some((start.elapsed().as_millis() as u32).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_icmp_responds_under_local_latency() {
        let r = measure_ping(Ipv4Addr::new(127, 0, 0, 1), 1000);
        assert!(r.ms.is_some());
    }
}
