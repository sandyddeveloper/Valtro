//! Real Windows listening TCP port watcher (`GetExtendedTcpTable` + PID binary resolver)
//! and guarded dev-process termination. Scans only while Dev Hub is open.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
    MIB_TCP_STATE_LISTEN, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

use crate::task_manager::sys::ProcReader;

#[derive(Clone, Debug, PartialEq)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub process: String,
    pub v6: bool,
    pub is_dev: bool,
}

const DEV_PROCS: [&str; 13] = [
    "node", "bun", "deno", "python", "uvicorn", "gunicorn", "cargo", "rustc",
    "vite", "go", "java", "postgres", "mysqld",
];

pub fn is_likely_dev(process: &str, port: u16) -> bool {
    let low = process.trim_end_matches(".exe").to_ascii_lowercase();
    DEV_PROCS.iter().any(|p| low.contains(p)) || matches!(port, 80 | 443 | 3000..=3999 | 4000..=4999 | 5000..=5999 | 8000..=9999)
}

pub fn port_from_be(be_port: u32) -> u16 {
    u16::from_be((be_port & 0xFFFF) as u16)
}

pub fn list_listening_ports() -> Vec<ListeningPort> {
    let mut reader = ProcReader::default();
    let procs = reader.read();
    let find_name = |pid: u32| -> String {
        if pid == 0 { return "Idle".into(); }
        if pid == 4 { return "System".into(); }
        procs.iter().find(|p| p.id.pid == pid).map(|p| p.image.clone()).unwrap_or_else(|| format!("PID {pid}"))
    };
    let mut out = Vec::new();
    collect_v4(&find_name, &mut out);
    collect_v6(&find_name, &mut out);
    out.sort_by(|a, b| b.is_dev.cmp(&a.is_dev).then_with(|| a.port.cmp(&b.port)).then_with(|| a.pid.cmp(&b.pid)));
    out.dedup_by(|a, b| a.port == b.port && a.pid == b.pid);
    out
}

fn collect_v4(find_name: &dyn Fn(u32) -> String, out: &mut Vec<ListeningPort>) {
    let mut size = 0u32;
    let _ = unsafe { GetExtendedTcpTable(None, &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) };
    if size < 4 { return; }
    let mut buf = vec![0u8; size as usize];
    let r = unsafe { GetExtendedTcpTable(Some(buf.as_mut_ptr().cast::<c_void>()), &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) };
    if r != 0 { return; }
    unsafe {
        let table = &*(buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>());
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if row.dwState != MIB_TCP_STATE_LISTEN.0 as u32 { continue; }
            let port = port_from_be(row.dwLocalPort);
            let process = find_name(row.dwOwningPid);
            let is_dev = is_likely_dev(&process, port);
            out.push(ListeningPort { port, pid: row.dwOwningPid, process, v6: false, is_dev });
        }
    }
}

fn collect_v6(find_name: &dyn Fn(u32) -> String, out: &mut Vec<ListeningPort>) {
    let mut size = 0u32;
    let _ = unsafe { GetExtendedTcpTable(None, &mut size, false, AF_INET6.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) };
    if size < 4 { return; }
    let mut buf = vec![0u8; size as usize];
    let r = unsafe { GetExtendedTcpTable(Some(buf.as_mut_ptr().cast::<c_void>()), &mut size, false, AF_INET6.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) };
    if r != 0 { return; }
    unsafe {
        let table = &*(buf.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>());
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
        for row in rows {
            if row.dwState != MIB_TCP_STATE_LISTEN.0 as u32 { continue; }
            let port = port_from_be(row.dwLocalPort);
            let process = find_name(row.dwOwningPid);
            let is_dev = is_likely_dev(&process, port);
            out.push(ListeningPort { port, pid: row.dwOwningPid, process, v6: true, is_dev });
        }
    }
}

pub fn open_localhost(port: u16) {
    let url = format!("http://localhost:{port}");
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL); }
}

pub fn kill_pid(pid: u32) -> Result<(), String> {
    if pid <= 4 || pid == std::process::id() {
        return Err("Protected system process".into());
    }
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_TERMINATE, false, pid).map_err(|_| "Protected (needs Admin)".to_string())?;
        let res = TerminateProcess(h, 1);
        let _ = CloseHandle(h);
        res.map_err(|_| "Couldn't stop process".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_byte_order_and_dev_heuristic_work() {
        assert_eq!(port_from_be(u32::from(3000u16.to_be())), 3000);
        assert!(is_likely_dev("node.exe", 5173));
        assert!(is_likely_dev("svchost.exe", 8080));
        assert!(!is_likely_dev("svchost.exe", 49672));
    }

    #[test]
    #[ignore = "reads real Windows listening TCP port table"]
    fn live_windows_tcp_listener_scan_succeeds() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bound = listener.local_addr().unwrap().port();
        let all = list_listening_ports();
        println!("listening_total={} test_port={bound}", all.len());
        assert!(all.iter().any(|p| p.port == bound && p.pid == std::process::id()));
    }
}
