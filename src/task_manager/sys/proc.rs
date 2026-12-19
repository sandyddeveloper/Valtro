//! Process snapshot reader backed by `NtQuerySystemInformation`.

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING};

use super::super::calc::{ProcId, ProcRaw};

/// The documented head of SYSTEM_PROCESS_INFORMATION. windows-rs hides the
/// private working set and the times inside `Reserved1`.
#[repr(C)]
struct SpiHead {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: i64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: i64,
    user_time: i64,
    kernel_time: i64,
    image_name: UNICODE_STRING,
    base_priority: i32,
    unique_process_id: usize,
}
const _: () = assert!(std::mem::offset_of!(SpiHead, image_name) == 56);
const _: () = assert!(std::mem::offset_of!(SpiHead, unique_process_id) == 80);

/// Reusable buffer for the process snapshot (one syscall per tick).
#[derive(Default)]
pub struct ProcReader {
    buf: Vec<u64>,
}

impl ProcReader {
    /// Every process except the System Idle Process (pid 0).
    pub fn read(&mut self) -> Vec<ProcRaw> {
        if self.buf.is_empty() {
            self.buf = vec![0; 64 * 1024];
        }
        loop {
            let bytes = (self.buf.len() * 8) as u32;
            let mut needed = 0u32;
            let st = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.buf.as_mut_ptr().cast(),
                    bytes,
                    &mut needed,
                )
            };
            if st == STATUS_INFO_LENGTH_MISMATCH {
                // Processes can start between calls; leave headroom.
                self.buf = vec![0; (needed as usize + 64 * 1024) / 8];
                continue;
            }
            if st.is_err() {
                return Vec::new();
            }
            return unsafe { parse_spi(self.buf.as_ptr().cast(), bytes as usize) };
        }
    }
}

unsafe fn parse_spi(base: *const u8, len: usize) -> Vec<ProcRaw> {
    let mut out = Vec::with_capacity(400);
    let mut off = 0usize;
    loop {
        if off + size_of::<SpiHead>() > len {
            break;
        }
        let e = unsafe { &*(base.add(off) as *const SpiHead) };
        let pid = e.unique_process_id as u32;
        if pid != 0 {
            let name = &e.image_name;
            let image = if name.Buffer.is_null() || name.Length == 0 {
                if pid == 4 { "System".to_string() } else { String::new() }
            } else {
                let s = unsafe { std::slice::from_raw_parts(name.Buffer.0, name.Length as usize / 2) };
                String::from_utf16_lossy(s)
            };
            out.push(ProcRaw {
                id: ProcId { pid, create_time: e.create_time as u64 },
                image,
                cpu_100ns: (e.kernel_time + e.user_time) as u64,
                private_ws: e.working_set_private_size.max(0) as u64,
            });
        }
        if e.next_entry_offset == 0 {
            break;
        }
        off += e.next_entry_offset as usize;
    }
    out
}
