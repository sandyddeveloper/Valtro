//! Microsoft Office COM automation helpers and owned process lifecycle.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, DISP_E_PARAMNOTFOUND, HWND, LPARAM, RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER,
};
use windows::Win32::System::Com::{
    DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO, IDispatch,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ERROR};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::{BOOL, Error, GUID, HRESULT, HSTRING, PCWSTR, Result};

/// A busy Office is asked again this often, for this long (or, when it should
/// stop, just long enough to tidy up).
const AGAIN: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_secs(60);
const HURRY: Duration = Duration::from_secs(2);
/// Excel's own word for being busy.
const EXCEL_BUSY: HRESULT = HRESULT(0x800AC472_u32 as i32);
/// An Office that was told to quit is gone by then.
const LEAVING: Duration = Duration::from_secs(5);

/// A left-out argument.
pub(super) fn none() -> VARIANT {
    let inner = VARIANT_0_0 {
        vt: VT_ERROR,
        wReserved1: 0,
        wReserved2: 0,
        wReserved3: 0,
        Anonymous: VARIANT_0_0_0 { scode: DISP_E_PARAMNOTFOUND.0 },
    };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(inner) } }
}

pub(super) fn text(p: &Path) -> VARIANT {
    VARIANT::from(p.to_string_lossy().as_ref())
}

/// An Office object, used by the names of its members; and whether to hurry.
pub(super) struct Obj<'a>(pub(super) IDispatch, pub(super) &'a AtomicBool);

impl<'a> Obj<'a> {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT> {
        // Arguments go last to first.
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let mut put = DISPID_PROPERTYPUT;
        let mut params = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        if flags == DISPATCH_PROPERTYPUT {
            params.rgdispidNamedArgs = &mut put;
            params.cNamedArgs = 1;
        }
        let name = HSTRING::from(name);
        let since = Instant::now();
        loop {
            let mut id = 0;
            let mut out = VARIANT::default();
            let mut what = EXCEPINFO::default();
            // SAFETY: everything pointed at lives to the end of this turn.
            let done = unsafe {
                self.0
                    .GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)
                    .and_then(|()| {
                        self.0.Invoke(id, &GUID::zeroed(), 0, flags, &params, Some(&mut out), Some(&mut what), None)
                    })
            };
            let code = match (&done, what.scode) {
                (Err(e), 0) => e.code(),
                (_, code) => HRESULT(code),
            };
            // SAFETY: filled by this call or empty, and not used after this.
            unsafe {
                std::mem::ManuallyDrop::drop(&mut what.bstrSource);
                std::mem::ManuallyDrop::drop(&mut what.bstrDescription);
                std::mem::ManuallyDrop::drop(&mut what.bstrHelpFile);
            }
            let patience = if self.1.load(Ordering::Relaxed) { HURRY } else { PATIENCE };
            match done {
                Ok(()) => return Ok(out),
                Err(_)
                    if [RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER, EXCEL_BUSY].contains(&code)
                        && since.elapsed() < patience =>
                {
                    std::thread::sleep(AGAIN)
                }
                // Its description names the file: that stays out of the log.
                Err(_) => return Err(Error::new(code, name.to_string_lossy())),
            }
        }
    }

    pub(super) fn call(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }

    pub(super) fn set(&self, name: &str, v: VARIANT) -> Result<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[v]).map(|_| ())
    }

    pub(super) fn object(&self, name: &str, args: &[VARIANT]) -> Result<Obj<'a>> {
        IDispatch::try_from(&self.call(name, args)?).map(|o| Obj(o, self.1))
    }

    pub(super) fn number(&self, name: &str) -> Result<i32> {
        i32::try_from(&self.call(name, &[])?)
    }

    pub(super) fn words(&self, name: &str) -> Result<String> {
        windows::core::BSTR::try_from(&self.call(name, &[])?).map(|s| String::from_utf16_lossy(&s))
    }
}

/// The running programs: number, parent's number, name.
pub(super) fn processes() -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    out
}

/// The `exe` Windows started for us: new since `before`, and started by a
/// Windows service, as no program is that the user opens.
pub(super) fn ours(exe: &str, before: &[u32], now: &[(u32, u32, String)]) -> Option<u32> {
    let is = |name: &str, want: &str| name.eq_ignore_ascii_case(want);
    let by_service = |parent: u32| now.iter().any(|(id, _, name)| *id == parent && is(name, "svchost.exe"));
    now.iter().find(|(id, parent, name)| is(name, exe) && !before.contains(id) && by_service(*parent)).map(|p| p.0)
}

/// The user sees an Office window of `pid`; a mere question isn't one.
pub(super) fn shows_a_window(pid: u32) -> bool {
    const MAIN: [&str; 4] = ["OpusApp", "XLMAIN", "PPTFrameClass", "PP12FrameClass"];

    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the pair below, which outlives the call.
        let (pid, found) = unsafe { &mut *(l.0 as *mut (u32, bool)) };
        let mut of = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut of)) };
        if of == *pid && unsafe { IsWindowVisible(h) }.as_bool() {
            let mut class = [0u16; 32];
            let n = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
            *found |= MAIN.contains(&String::from_utf16_lossy(&class[..n]).as_str());
        }
        BOOL::from(!*found)
    }
    let mut ask = (pid, false);
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&raw mut ask as isize));
    }
    ask.1
}

/// Ends the Office we started, unless the user sees something in it: a file
/// they opened meanwhile may have landed there.
pub fn end(pid: u32) {
    if pid == 0 || shows_a_window(pid) {
        return;
    }
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

/// Waits until a program that was told to quit is gone: the next file must
/// not go to one that is closing.
pub(super) fn wait_gone(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, LEAVING.as_millis() as u32);
            let _ = CloseHandle(h);
        }
    }
}
