//! Critically-damped spring scroll physics and DwmFlush display-sync frame ticker.

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const OMEGA: f32 = 30.0;
pub const BOOST: f32 = 1.2;
const REST_DIST: f32 = 0.05;
const REST_SPEED: f32 = 4.0;
const MAX_DT: f32 = 0.05;
const FLICK_MS: u64 = 220;
const KEEP_ON_MS: u64 = 140;
const FAST_MS: u64 = 90;
const TURN_PAUSE_MS: u64 = 250;

pub fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Scroll impulse requested by a panel click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Request {
    By(f32),
    Stop,
}

/// Critically-damped spring scroll position controller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glide {
    pub(crate) target: f32,
    pos: f32,
    pub(crate) speed: f32,
    part: f32,
    last_page: u64,
    last_turn: u64,
    run: u32,
}

impl Glide {
    pub fn pos(&self) -> f32 {
        self.pos
    }

    pub fn moving(&self) -> bool {
        (self.pos - self.target).abs() > REST_DIST || self.speed.abs() > REST_SPEED
    }

    pub fn jump(&mut self, at: f32) {
        *self = Self { target: at, pos: at, speed: 0.0, part: 0.0, ..*self };
    }

    pub fn wheel(&mut self, delta: i32, step: f32, max: f32) {
        if (self.target - self.pos) * -(delta as f32) < 0.0 {
            self.target = self.pos;
        }
        self.target = (self.target - delta as f32 / 120.0 * step).clamp(0.0, max.max(0.0));
    }

    pub fn wheel_pages(&mut self, delta: i32, page: f32, max: f32, now: u64) {
        if page <= 0.0 {
            return;
        }
        let turn = -(delta as f32) / 120.0;
        if turn * self.part < 0.0 {
            self.part = 0.0;
        }
        if now.saturating_sub(self.last_turn) > TURN_PAUSE_MS {
            self.run = 0;
        }
        self.last_turn = now;
        let gap = match self.run {
            0 => 0,
            1 => FLICK_MS,
            2 | 3 => KEEP_ON_MS,
            _ => FAST_MS,
        };
        if now.saturating_sub(self.last_page) < gap {
            return;
        }
        self.part += turn;
        if self.part.abs() >= 1.0 {
            let one = self.part.signum();
            self.part = 0.0;
            let from = (self.target / page).round() * page;
            self.target = (from + one * page).clamp(0.0, max.max(0.0));
            self.last_page = now;
            self.run += 1;
        }
    }

    pub fn shift(&mut self, by: f32, max: f32) {
        self.target = (self.target + by).clamp(0.0, max.max(0.0));
    }

    pub fn limit(&mut self, max: f32) {
        self.target = self.target.clamp(0.0, max.max(0.0));
        self.pos = self.pos.clamp(0.0, max.max(0.0));
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, MAX_DT);
        let e = (-OMEGA * dt).exp();
        let from = self.pos - self.target;
        let carry = (self.speed + OMEGA * from) * dt;
        self.pos = self.target + (from + carry) * e;
        self.speed = (self.speed - OMEGA * carry) * e;
        if !self.moving() {
            self.pos = self.target;
            self.speed = 0.0;
        }
        self.pos
    }
}

/// RAII background DWM vsync frame ticker posting one wake message per frame.
pub struct Frames {
    stop: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
}

impl Frames {
    pub fn start(hwnd: isize, msg: u32) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(true));
        let (s, r) = (stop.clone(), ready.clone());
        let _ = std::thread::Builder::new().name("frames".into()).spawn(move || {
            use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
            use windows::Win32::Graphics::Dwm::DwmFlush;
            use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
            while !s.load(Ordering::Relaxed) {
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }
                if s.load(Ordering::Relaxed) {
                    break;
                }
                if r.swap(false, Ordering::AcqRel) {
                    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0)) };
                }
            }
        });
        Self { stop, ready }
    }

    pub fn done(&self) {
        self.ready.store(true, Ordering::Release);
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
