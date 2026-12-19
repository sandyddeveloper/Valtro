//! Live compositor pixel verification tests (`#[ignore]`d on headless runs).

use super::*;
use crate::layout::{RectF, RectI};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const W: i32 = 420;
const H: i32 = 60;
const RED: Rgba = Rgba(255, 0, 0, 255);

fn wait(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn red(at: RectI) -> Option<(i32, i32, i32, i32)> {
    let shot = crate::tools::capture::grab(at).unwrap();
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for (k, p) in shot.px.chunks_exact(4).enumerate() {
        if p[2] > 200 && p[1] < 60 && p[0] < 60 {
            let (x, y) = (k as i32 % W, k as i32 / W);
            b = Some(b.map_or((x, y, x + 1, y + 1), |b| (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1))));
        }
    }
    b
}

struct Stage {
    _dev: RenderDevice,
    hwnd: HWND,
    at: RectI,
    _queue: windows::System::DispatcherQueueController,
}

impl Stage {
    fn new() -> (Stage, IslandVisual) {
        let _queue = crate::ui_thread().unwrap();
        let dev = RenderDevice::new().unwrap();
        let at = RectI { left: 40, top: 200, right: 40 + W, bottom: 200 + H };
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe { CreateWindowExW(ex, w!("Static"), w!("PixelPerch test"), WS_POPUP, at.left, at.top, W, H, None, None, None, None).unwrap() };
        let mut v = IslandVisual::new(&dev, hwnd).unwrap();
        v.resize_content(&dev, W as f32, H as f32).unwrap();
        unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), at.left, at.top, W, H, SWP_SHOWWINDOW | SWP_NOACTIVATE).unwrap() };
        (Stage { _dev: dev, hwnd, at, _queue }, v)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

fn solid(c: Rgba) -> Theme {
    Theme { backdrop: Backdrop::Solid, tint: c, ..Theme::default() }
}

#[test]
#[ignore = "shows a window and reads its pixels"]
fn live_highlight_is_where_it_was_put() {
    let (stage, mut v) = Stage::new();
    v.set_theme(&solid(Rgba(0, 0, 0, 255))).unwrap();
    v.set_shape(Vector2 { x: W as f32, y: H as f32 }, Vector2::default(), 0.0, None, 0.0, false).unwrap();
    let mut show = |r: Option<(f32, f32, f32)>, ms: u64| {
        v.set_highlight(r.map(|(x, y, side)| RectF { x, y, w: side, h: side }), 8.0, RED).unwrap();
        wait(ms);
    };
    let mut wrong = Vec::new();
    for (rest, gap) in [(0, 0), (0, 30), (0, 125), (130, 0), (130, 30), (130, 125), (400, 0), (400, 125)] {
        show(Some((20.0, 4.0, 48.0)), 300);
        show(Some((100.0, 4.0, 48.0)), rest);
        show(None, gap);
        show(Some((170.0, 12.0, 34.0)), 450);
        let seen = red(stage.at);
        if seen != Some((170, 12, 204, 46)) {
            wrong.push((rest, gap, seen));
        }
        show(None, 150);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "shows a window and reads its pixels"]
fn live_a_spring_starts_where_the_shape_was_put() {
    let (stage, mut v) = Stage::new();
    v.set_theme(&solid(RED)).unwrap();
    let mut wrong = Vec::new();
    for settled in [true, false] {
        v.set_shape(Vector2 { x: 60.0, y: 20.0 }, Vector2 { x: 300.0, y: 30.0 }, 0.0, None, 0.0, false).unwrap();
        wait(if settled { 300 } else { 0 });
        v.set_shape(Vector2 { x: 80.0, y: 10.0 }, Vector2 { x: 200.0, y: 40.0 }, 0.0, None, 0.0, false).unwrap();
        v.set_shape(Vector2 { x: 200.0, y: 50.0 }, Vector2 { x: 100.0, y: 5.0 }, 0.0, None, 0.0, true).unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(400) {
            let before = settled && start.elapsed() < Duration::from_millis(17);
            if let Some(seen) = red(stage.at).filter(|s| (s.0 < 85 || s.0 > 201) && !(before && s.0 == 300)) {
                wrong.push((settled, start.elapsed().as_millis(), seen));
            }
            wait(4);
        }
        wait(600);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "shows a window and reads its pixels"]
fn live_shape_is_where_it_was_put() {
    let (stage, mut v) = Stage::new();
    v.set_theme(&solid(RED)).unwrap();
    let mut shape = |x: f32, y: f32, w: f32, h: f32, animate: bool, ms: u64| {
        v.set_shape(Vector2 { x: w, y: h }, Vector2 { x, y }, 0.0, None, 0.0, animate).unwrap();
        wait(ms);
    };
    let mut wrong = Vec::new();
    for gap in [0, 30, 125, 300, 600] {
        shape(20.0, 4.0, 100.0, 40.0, false, 100);
        shape(120.0, 4.0, 140.0, 40.0, true, gap);
        shape(200.0, 14.0, 90.0, 36.0, false, 450);
        if red(stage.at) != Some((200, 14, 290, 50)) {
            wrong.push((gap, red(stage.at)));
        }
        shape(60.0, 8.0, 120.0, 30.0, true, gap);
        shape(60.0, 8.0, 120.0, 30.0, false, 450);
        if red(stage.at) != Some((60, 8, 180, 38)) {
            wrong.push((gap, red(stage.at)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
