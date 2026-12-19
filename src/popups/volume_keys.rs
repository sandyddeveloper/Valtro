//! Low-level volume-key interception hook preventing duplicate Windows volume popups.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_RCONTROL, VK_RWIN, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN,
    WM_QUIT, WM_SYSKEYDOWN,
};

use crate::controls::audio::Audio;
use crate::log;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VolumeKey {
    Up,
    Down,
    Mute,
}

impl VolumeKey {
    fn from_raw(v: usize) -> Option<VolumeKey> {
        [VolumeKey::Up, VolumeKey::Down, VolumeKey::Mute].into_iter().find(|k| *k as usize == v)
    }
}

pub fn take_key(vk: u32, taking: bool) -> Option<VolumeKey> {
    if !taking {
        return None;
    }
    match u16::try_from(vk).ok()? {
        k if k == VK_VOLUME_UP.0 => Some(VolumeKey::Up),
        k if k == VK_VOLUME_DOWN.0 => Some(VolumeKey::Down),
        k if k == VK_VOLUME_MUTE.0 => Some(VolumeKey::Mute),
        _ => None,
    }
}

pub fn next_level(level: f32, up: bool) -> f32 {
    let pct = (level.clamp(0.0, 1.0) * 100.0).round() as i32;
    let next = if up { pct / 2 * 2 + 2 } else { (pct + 1) / 2 * 2 - 2 };
    next.clamp(0, 100) as f32 / 100.0
}

static TAKING: AtomicBool = AtomicBool::new(false);
static LAST_VOLUME_KEY_MS: AtomicU64 = AtomicU64::new(0);
static VOICE_CHORD_HELD: AtomicBool = AtomicBool::new(false);
static LAST_VOICE_CHORD_UP_MS: AtomicU64 = AtomicU64::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
const WM_VOLUME_KEY: u32 = WM_APP + 1;

pub fn ctrl_win_down() -> bool {
    unsafe {
        let ctrl = GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0
            || GetAsyncKeyState(i32::from(VK_LCONTROL.0)) < 0
            || GetAsyncKeyState(i32::from(VK_RCONTROL.0)) < 0;
        let win = GetAsyncKeyState(i32::from(VK_LWIN.0)) < 0 || GetAsyncKeyState(i32::from(VK_RWIN.0)) < 0;
        ctrl && win
    }
}

pub fn recent_volume_key() -> bool {
    let last = LAST_VOLUME_KEY_MS.load(Ordering::Relaxed);
    last != 0 && unsafe { GetTickCount64() }.saturating_sub(last) <= 600
}

pub fn voice_chord_recent() -> bool {
    if ctrl_win_down() {
        return true;
    }
    let up = LAST_VOICE_CHORD_UP_MS.load(Ordering::Relaxed);
    up != 0 && unsafe { GetTickCount64() }.saturating_sub(up) <= 1200
}

pub fn set_taking(on: bool) {
    TAKING.store(on, Ordering::Relaxed);
}

/// RAII thread-owned low-level hook translating intercepted volume keys to Core Audio updates.
pub struct VolumeKeys {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl VolumeKeys {
    pub fn start() -> Result<VolumeKeys, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("volume-keys".into())
            .spawn(move || run(&tx))
            .map_err(|e| format!("volume keys thread: {e}"))?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(VolumeKeys { thread_id, handle: Some(handle) }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => Err("volume keys thread ended early".into()),
        }
    }
}

impl Drop for VolumeKeys {
    fn drop(&mut self) {
        unsafe { let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)); }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run(ready: &Sender<Result<u32, String>>) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let audio = match Audio::new() {
        Ok(a) => a,
        Err(e) => {
            let _ = ready.send(Err(format!("volume keys audio: {e}")));
            return;
        }
    };
    let mut msg = MSG::default();
    let id = unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    THREAD.store(id, Ordering::Relaxed);
    let hook = unsafe { GetModuleHandleW(None).and_then(|m| SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(m.into()), 0)) };
    let hook = match hook {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(format!("volume keys hook: {e}")));
            return;
        }
    };
    let _ = ready.send(Ok(id));
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        if msg.message == WM_VOLUME_KEY
            && let Some(key) = VolumeKey::from_raw(msg.wParam.0)
            && let Err(e) = apply(&audio, key)
        {
            log::debug(&format!("volume key failed: {e}"));
        }
    }
    unsafe { let _ = UnhookWindowsHookEx(hook); }
    THREAD.store(0, Ordering::Relaxed);
}

fn apply(audio: &Audio, key: VolumeKey) -> windows::core::Result<()> {
    let Some((level, muted)) = audio.volume() else { return Ok(()) };
    match key {
        VolumeKey::Mute => audio.set_speaker_mute(!muted),
        VolumeKey::Up => audio.set_volume(next_level(level, true)),
        VolumeKey::Down => audio.set_volume(next_level(level, false)),
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let vk = k.vkCode;
        let is_down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if vk == u32::from(VK_LCONTROL.0) || vk == u32::from(VK_RCONTROL.0) || vk == u32::from(VK_CONTROL.0) || vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0) {
            if is_down {
                if ctrl_win_down() { VOICE_CHORD_HELD.store(true, Ordering::Relaxed); }
            } else if VOICE_CHORD_HELD.swap(false, Ordering::Relaxed) {
                LAST_VOICE_CHORD_UP_MS.store(unsafe { GetTickCount64() }, Ordering::Relaxed);
            }
        }
        if matches!(take_key(vk, true), Some(_)) && is_down {
            LAST_VOLUME_KEY_MS.store(unsafe { GetTickCount64() }, Ordering::Relaxed);
        }
        if let Some(key) = take_key(vk, TAKING.load(Ordering::Relaxed)) {
            if is_down {
                unsafe { let _ = PostThreadMessageW(THREAD.load(Ordering::Relaxed), WM_VOLUME_KEY, WPARAM(key as usize), LPARAM(0)); }
            }
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP};

    #[test]
    fn volume_keys_are_taken_but_typed_keys_pass() {
        let vk = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| u32::from(k.0);
        assert_eq!(take_key(vk(VK_VOLUME_UP), true), Some(VolumeKey::Up));
        assert_eq!(take_key(vk(VK_VOLUME_DOWN), true), Some(VolumeKey::Down));
        assert_eq!(take_key(vk(VK_VOLUME_MUTE), true), Some(VolumeKey::Mute));
        assert_eq!(take_key(vk(VK_A), true), None);
        assert_eq!(take_key(vk(VK_VOLUME_UP), false), None);
    }

    #[test]
    fn volume_steps_by_two_like_windows() {
        let pct = |v: f32| (v * 100.0).round() as i32;
        assert_eq!(pct(next_level(0.42, true)), 44);
        assert_eq!(pct(next_level(0.42, false)), 40);
        assert_eq!(pct(next_level(0.43, true)), 44);
        assert_eq!(pct(next_level(0.43, false)), 42);
        assert_eq!(pct(next_level(1.0, true)), 100);
        assert_eq!(pct(next_level(0.01, false)), 0);
        assert_eq!(pct(next_level(0.0, false)), 0);
    }

    #[test]
    fn key_round_trips_through_the_thread_message() {
        for k in [VolumeKey::Up, VolumeKey::Down, VolumeKey::Mute] {
            assert_eq!(VolumeKey::from_raw(k as usize), Some(k));
        }
        assert_eq!(VolumeKey::from_raw(9), None);
    }
}
