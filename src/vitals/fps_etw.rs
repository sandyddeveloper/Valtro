//! On-demand `Microsoft-Windows-DxgKrnl` real-time ETW Present frame-rate counter.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
    EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
    EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW, PROCESSTRACE_HANDLE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, ProcessTrace, StartTraceW,
    TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
};
use windows::core::{GUID, PCWSTR, PWSTR, w};

const TRACE_NAME: &str = "ValtroFpsTrace";
const INVALID_TRACE: u64 = u64::MAX;
const DXGKRNL_GUID: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const KW_PRESENT: u64 = 0x8000_000;
const EVENT_PRESENT: u16 = 184;
const MIN_FRAME_DT_MS: f32 = 2.0;

#[derive(Default)]
pub(super) struct PidFrames {
    pub last_ts: Option<i64>,
    pub deltas_ms: Vec<f32>,
    pub count: u32,
}

#[derive(Default)]
struct EtwShared {
    by_pid: HashMap<u32, PidFrames>,
}

static ETW_ACTIVE: Mutex<Option<Arc<Mutex<EtwShared>>>> = Mutex::new(None);

unsafe extern "system" fn on_event(rec: *mut EVENT_RECORD) {
    let Some(ev) = (unsafe { rec.as_ref() }) else { return };
    let id = ev.EventHeader.EventDescriptor.Id;
    if id != EVENT_PRESENT {
        return;
    }
    let pid = ev.EventHeader.ProcessId;
    if pid == 0 {
        return;
    }
    let ts = ev.EventHeader.TimeStamp;
    if let Ok(guard) = ETW_ACTIVE.try_lock()
        && let Some(shared) = guard.as_ref()
        && let Ok(mut st) = shared.lock()
    {
        let entry = st.by_pid.entry(pid).or_default();
        if let Some(prev) = entry.last_ts {
            if ts <= prev {
                return;
            }
            let dt = (ts - prev) as f32 / 10_000.0;
            // Coalesce multi-plane / multi-swapchain overlay sub-presents in the same frame.
            if dt < MIN_FRAME_DT_MS {
                return;
            }
            if dt < 500.0 {
                entry.deltas_ms.push(dt);
            }
        }
        entry.count += 1;
        entry.last_ts = Some(ts);
    }
}

struct TraceBuf {
    raw: Vec<u8>,
}

impl TraceBuf {
    fn new() -> Self {
        let name: Vec<u16> = TRACE_NAME.encode_utf16().chain([0]).collect();
        let base = size_of::<EVENT_TRACE_PROPERTIES>();
        let total = base + name.len() * 2 + 16;
        let mut raw = vec![0u8; total];
        let p = unsafe { &mut *raw.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>() };
        p.Wnode.BufferSize = total as u32;
        p.Wnode.ClientContext = 2;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.BufferSize = 16;
        p.MinimumBuffers = 2;
        p.MaximumBuffers = 4;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.FlushTimer = 1;
        p.LoggerNameOffset = base as u32;
        let dst = unsafe { raw.as_mut_ptr().add(base).cast::<u16>() };
        unsafe { std::ptr::copy_nonoverlapping(name.as_ptr(), dst, name.len()) };
        Self { raw }
    }

    fn ptr(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.raw.as_mut_ptr().cast()
    }
}

/// Owns an active real-time ETW trace handle when permitted by Windows.
pub(super) struct EtwSession {
    shared: Arc<Mutex<EtwShared>>,
    session: CONTROLTRACE_HANDLE,
    trace: PROCESSTRACE_HANDLE,
}

impl EtwSession {
    pub fn open() -> Option<Self> {
        let mut stop_old = TraceBuf::new();
        unsafe { let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), w!("ValtroFpsTrace"), stop_old.ptr(), EVENT_TRACE_CONTROL_STOP); }
        let mut props = TraceBuf::new();
        let mut session = CONTROLTRACE_HANDLE::default();
        if unsafe { StartTraceW(&mut session, w!("ValtroFpsTrace"), props.ptr()) } != ERROR_SUCCESS {
            return None;
        }
        let rc = unsafe {
            EnableTraceEx2(session, &DXGKRNL_GUID, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, KW_PRESENT, 0, 0, None)
        };
        if rc != ERROR_SUCCESS {
            let mut s = TraceBuf::new();
            unsafe { let _ = ControlTraceW(session, PCWSTR::null(), s.ptr(), EVENT_TRACE_CONTROL_STOP); }
            return None;
        }
        let shared = Arc::new(Mutex::new(EtwShared::default()));
        if let Ok(mut slot) = ETW_ACTIVE.lock() {
            *slot = Some(Arc::clone(&shared));
        }
        let mut logger: Vec<u16> = TRACE_NAME.encode_utf16().chain([0]).collect();
        let mut log = EVENT_TRACE_LOGFILEW::default();
        log.LoggerName = PWSTR(logger.as_mut_ptr());
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        let trace = unsafe { OpenTraceW(&mut log) };
        if trace.Value == INVALID_TRACE {
            let mut s = TraceBuf::new();
            unsafe { let _ = ControlTraceW(session, PCWSTR::null(), s.ptr(), EVENT_TRACE_CONTROL_STOP); }
            return None;
        }
        let raw_h = trace.Value;
        let _ = std::thread::Builder::new().name("vitals-etw".into()).spawn(move || unsafe {
            let h = PROCESSTRACE_HANDLE { Value: raw_h };
            let _ = ProcessTrace(&[h], None, None);
        });
        Some(Self { shared, session, trace })
    }

    pub fn take_active(&self, fg_pid: u32) -> Option<(u32, u32, Vec<f32>)> {
        let mut st = self.shared.lock().ok()?;
        let best = st
            .by_pid
            .get(&fg_pid)
            .filter(|p| p.count >= 2)
            .map(|p| (fg_pid, p.count, p.deltas_ms.clone()))
            .or_else(|| {
                st.by_pid
                    .iter()
                    .filter(|&(&pid, p)| pid != 0 && p.count >= 4)
                    .max_by_key(|(_, p)| p.count)
                    .map(|(&pid, p)| (pid, p.count, p.deltas_ms.clone()))
            });
        for v in st.by_pid.values_mut() {
            v.count = 0;
            v.deltas_ms.clear();
        }
        best
    }
}

impl Drop for EtwSession {
    fn drop(&mut self) {
        if self.session.Value != 0 {
            let mut stop_buf = TraceBuf::new();
            unsafe { let _ = ControlTraceW(self.session, PCWSTR::null(), stop_buf.ptr(), EVENT_TRACE_CONTROL_STOP); }
        }
        if self.trace.Value != INVALID_TRACE {
            unsafe { let _ = CloseTrace(self.trace); }
        }
        if let Ok(mut slot) = ETW_ACTIVE.lock() {
            *slot = None;
        }
    }
}
