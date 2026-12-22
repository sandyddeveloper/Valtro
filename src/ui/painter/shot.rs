//! Headless WARP software rendering utilities for snapshot and unit tests.

use super::*;
use crate::panels::PanelId;
use crate::ui::hit::HitRegion;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_MAP_OPTIONS_READ, D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice};
use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;

const SCALE: u32 = 2;

pub fn device() -> ID2D1Device {
    unsafe {
        let mut d3d = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).unwrap();
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        factory.CreateDevice(&d3d.unwrap().cast::<IDXGIDevice>().unwrap()).unwrap()
    }
}

pub fn drawn(dev: &ID2D1Device, (w, h): (u32, u32), scale: f32, offset: (i32, i32), back: Rgba, f: impl FnOnce(&mut Painter)) -> Vec<u8> {
    unsafe {
        let ctx = dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap();
        let size = D2D_SIZE_U { width: w + 64, height: h + 64 };
        let mut how = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let target = ctx.CreateBitmap(size, None, 0, &how).unwrap();
        how.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
        let read = ctx.CreateBitmap(size, None, 0, &how).unwrap();
        ctx.SetTarget(&target);
        ctx.BeginDraw();
        place(&ctx, scale, POINT { x: offset.0, y: offset.1 });
        ctx.Clear(Some(&d2d_color(back)));
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
        let (theme, cache) = (Theme::default(), TextCache::default());
        let brush = ctx.CreateSolidColorBrush(&d2d_color(theme.text), None).unwrap();
        f(&mut Painter { ctx: ctx.clone(), theme: &theme, dwrite: &dwrite, cache: &cache, brush, shapes: None });
        ctx.EndDraw(None, None).unwrap();
        read.CopyFromBitmap(None, &target, None).unwrap();
        let map = read.Map(D2D1_MAP_OPTIONS_READ).unwrap();
        let row = |y: u32| std::slice::from_raw_parts(map.bits.add(((y as i32 + offset.1) as u32 * map.pitch) as usize + offset.0 as usize * 4), w as usize * 4);
        let out = (0..h).flat_map(|y| row(y).iter().copied()).collect();
        read.Unmap().unwrap();
        out
    }
}

pub fn take(name: &str, w: u32, h: u32, f: impl FnOnce(&mut Painter)) {
    keep(name, w, h, Rgba(0x26, 0x2A, 0x2E, 0xFF), f);
}

pub fn clear(name: &str, w: u32, h: u32, f: impl FnOnce(&mut Painter)) {
    keep(name, w, h, Rgba(0, 0, 0, 0), f);
}

pub fn tab(id: PanelId, f: impl FnOnce(&mut Painter, RectF, &mut Vec<HitRegion>)) {
    tab_as(&format!("tab-{}", id.config_name()), id, f);
}

pub fn tab_as(name: &str, id: PanelId, f: impl FnOnce(&mut Painter, RectF, &mut Vec<HitRegion>)) {
    let order = crate::panels::panel_order(&crate::config::Config::default().panels);
    let island = crate::config::IslandCfg::default();
    let shoulders = 2.0 * crate::layout::shoulder_dip(&island, crate::layout::SizeClass::Expanded);
    let w = std::env::var("NP_WIDTH").ok().and_then(|w| w.parse().ok()).unwrap_or(island.expanded_w) - shoulders;
    clear(name, w as u32, 260, |p| {
        let mut hits = Vec::new();
        let full = RectF { x: 0.0, y: 0.0, w, h: 260.0 };
        let area = crate::ui::tabs::draw_tabs(p, full, &order, id, None, None, &mut hits);
        f(p, area, &mut hits);
    });
}

pub fn app_icon(p: &mut Painter, px: u32, glyph: char, c: Rgba) -> ID2D1Bitmap1 {
    unsafe {
        let how = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let icon = p.ctx.CreateBitmap(D2D_SIZE_U { width: px, height: px }, None, 0, &how).unwrap();
        let (before, mut at) = (p.ctx.GetTarget().unwrap(), Matrix3x2::default());
        p.ctx.GetTransform(&mut at);
        p.ctx.SetTarget(&icon);
        p.ctx.SetTransform(&Matrix3x2 { m11: 1.0, m22: 1.0, ..Default::default() });
        p.ctx.Clear(None);
        let all = RectF { x: 0.0, y: 0.0, w: px as f32, h: px as f32 };
        p.round_rect(all, all.w * 0.24, c);
        p.icon(glyph, all, all.w * 0.56, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
        p.ctx.SetTarget(&before);
        p.ctx.SetTransform(&at);
        icon
    }
}

pub fn landscape(p: &mut Painter, w: u32, h: u32, kind: usize) -> ID2D1Bitmap1 {
    const LOOKS: [[[f32; 3]; 4]; 6] = [
        [[38.0, 30.0, 92.0], [250.0, 140.0, 120.0], [255.0, 226.0, 170.0], [30.0, 22.0, 60.0]],
        [[20.0, 70.0, 120.0], [160.0, 220.0, 220.0], [255.0, 255.0, 235.0], [16.0, 60.0, 70.0]],
        [[10.0, 12.0, 40.0], [70.0, 50.0, 130.0], [230.0, 230.0, 255.0], [8.0, 8.0, 26.0]],
        [[230.0, 120.0, 90.0], [255.0, 214.0, 150.0], [255.0, 250.0, 220.0], [110.0, 40.0, 50.0]],
        [[90.0, 160.0, 150.0], [226.0, 240.0, 210.0], [255.0, 255.0, 255.0], [30.0, 80.0, 60.0]],
        [[150.0, 90.0, 160.0], [250.0, 190.0, 210.0], [255.0, 240.0, 240.0], [60.0, 30.0, 80.0]],
    ];
    let [top, low, sun, hill] = LOOKS[kind % LOOKS.len()];
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let turn = kind as f32 * 1.7;
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / h as f32, y as f32 / h as f32);
            let mut c = mix(top, low, v * 1.4);
            let d = ((u - 0.35 - 0.12 * turn.sin().abs()).powi(2) + (v - 0.42).powi(2)).sqrt();
            c = mix(c, sun, (0.13 - d) * h as f32 * 0.7);
            c = mix(c, sun, (0.5 - d).max(0.0) * 0.5);
            for row in 0..3 {
                let r = row as f32;
                let edge = 0.58 + 0.13 * r + 0.07 * (u * (3.0 + 1.3 * r) + turn + r * 2.0).sin() + 0.02 * (u * 11.0 + r).sin();
                c = mix(c, mix(low, hill, 0.45 + 0.27 * r), (v - edge) * h as f32);
            }
            px.extend([c[2] as u8, c[1] as u8, c[0] as u8, 0xFF]);
        }
    }
    let how = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, ..Default::default() };
    unsafe { p.ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr().cast()), w * 4, &how).unwrap() }
}

fn keep(name: &str, w: u32, h: u32, back: Rgba, f: impl FnOnce(&mut Painter)) {
    let px = drawn(&device(), (w * SCALE, h * SCALE), SCALE as f32, (0, 0), back, f);
    if let Some(dir) = std::env::var_os("NP_SHOTS") {
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{}x{}.raw", w * SCALE, h * SCALE)), px).unwrap();
    }
}
