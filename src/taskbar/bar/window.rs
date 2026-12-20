//! Dock Win32 window creation, geometry helpers, and lifetime management.

use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, WM_MOUSEACTIVATE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, Result, w};

use super::draw_items::icon_scale_for;
use super::snow::DockSnow;
use super::types::{BarHit, BarScene, DockDropHint, SHOULDER, flat_style, whole_px_dip};
use crate::config::{BarShape, BarStyle, StatusItem, TaskbarCfg, VerticalAlign, resolved_status_order};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::shoulder::Edge;
use crate::taskbar::geometry::{self, Side};
use crate::taskbar::hide::{Hiding, Place};
use crate::taskbar::layout::DockParts;
use crate::taskbar::lens::Lens;
use crate::taskbar::{appbar, drop, route};

pub const CLASS: PCWSTR = w!("ValtroBar");
pub(super) const ZERO: Vector2 = Vector2 { x: 0.0, y: 0.0 };

pub struct Bar {
    pub hwnd: HWND,
    pub monitor: MonitorInfo,
    pub visual: IslandVisual,
    /// Every part, in window DIPs.
    pub parts: DockParts,
    pub hits: Vec<(crate::layout::RectF, BarHit)>,
    /// The icons' growth under the pointer.
    pub lens: Lens,
    /// What was last drawn, to draw again as the icons grow.
    pub(super) scene: Option<BarScene>,
    /// The part the highlight is on, to keep it there as the parts move.
    pub(super) hovered: Option<BarHit>,
    /// The strip the dock has along its edge (physical px).
    pub area: RectI,
    /// The strip Windows holds for this dock as an app bar, if any.
    pub appbar: Option<RectI>,
    /// Where the window is (physical px); longer than `dock` while it shrinks.
    pub rect: RectI,
    /// Where the window was when its parts were laid out: `hits` count from
    /// there, also while the dock is tucked and the window only a strip.
    pub(super) laid: RectI,
    /// Where the dock is (physical px); `None` until the first draw.
    pub(super) dock: Option<RectI>,
    /// The same while it isn't swollen under the pointer.
    pub(super) rest: Option<RectI>,
    /// A shrink is animating; the window follows when it ends.
    pub(super) shrinking: bool,
    /// Where the window takes the pointer, when not all of it (see `clip`).
    pub(super) clipped: Option<RectI>,
    /// Whether it makes way for windows (see `hide`).
    pub hiding: Hiding,
    /// Sliding into its edge; the window becomes a strip when it ends.
    pub(super) tucking: bool,
    /// The pointer is pushing against its edge; `TIMER_EDGE` runs.
    pub edge_touched: bool,
    /// Temporarily opened vertically on the right via the right-center handle.
    pub right_open: bool,
    pub side: Side,
    /// Thickness and gap from the screen edge (DIP).
    pub(super) thick: f32,
    /// How large the app icons are, as far as the thickness allows.
    pub(super) icons: f32,
    pub(super) gap: f32,
    /// The edge a notch dock hangs from; `None` for an island.
    pub(super) hang: Option<Edge>,
    /// Along the screen's whole edge rather than fitted to its contents.
    pub full: bool,
    /// Down a side: icons start at the top rather than being centred.
    pub(super) top: bool,
    pub(super) style: BarStyle,
    pub(super) status_order: [StatusItem; 8],
    pub(in crate::taskbar) snow: DockSnow,
    pub(in crate::taskbar) drop_hint: Option<DockDropHint>,
}

fn register_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

fn create_window(r: RectI) -> Result<HWND> {
    register_class();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            w!("Valtro taskbar"),
            WS_POPUP,
            r.left,
            r.top,
            r.width(),
            r.height(),
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_HOSTBACKDROPBRUSH,
            (&on as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        );
        Ok(hwnd)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if let Some(r) = route(hwnd, msg, wp, lp) {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub(super) fn size_of_rect(r: RectI) -> Vector2 {
    Vector2 { x: r.width() as f32, y: r.height() as f32 }
}

/// Where `inner` starts inside `outer` (physical px).
pub(super) fn offset_in(inner: RectI, outer: RectI) -> Vector2 {
    Vector2 { x: (inner.left - outer.left) as f32, y: (inner.top - outer.top) as f32 }
}

pub(super) fn contains(outer: RectI, inner: RectI) -> bool {
    inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom
}

pub(super) fn rest_swell() -> f32 {
    Lens::full(0.0).swell()
}

pub(super) fn settles_in(window: RectI, dock: RectI, place: Place) -> bool {
    place == Place::Out && contains(window, dock)
}

pub(super) fn region_in(dock: RectI, window: RectI) -> RectI {
    RectI { left: dock.left - window.left, top: dock.top - window.top, right: dock.right - window.left, bottom: dock.bottom - window.top }
}

pub(super) fn edge_of(side: Side) -> Edge {
    match side {
        Side::Bottom => Edge::Bottom,
        Side::Top => Edge::Top,
        Side::Left => Edge::Left,
        Side::Right => Edge::Right,
    }
}

impl Bar {
    /// A dock on `side` of `mon`. It shows on its first draw.
    pub fn new(dev: &RenderDevice, mon: &MonitorInfo, cfg: &TaskbarCfg, side: Side) -> Result<Bar> {
        let style = cfg.style;
        let (thick, gap) = (cfg.effective_height_dip(), cfg.gap_dip());
        let notch = cfg.shape == BarShape::Notch;
        let hang = notch.then(|| edge_of(side));
        let full = cfg.width == crate::config::BarWidth::Full;
        let top = cfg.vertical_align == VerticalAlign::Top;
        let (edge, _) = flat_style(full, gap, style);
        let area = geometry::reserve_rect(mon.rect, mon.scale, thick + rest_swell(), edge, side);
        let first = geometry::dock_rect(area, mon.scale, thick, edge, thick, side, top);
        let hwnd = create_window(first)?;
        let mut visual = match IslandVisual::new(dev, hwnd) {
            Ok(v) => v,
            Err(e) => {
                unsafe { let _ = DestroyWindow(hwnd); }
                return Err(e);
            }
        };
        visual.set_pace(cfg.speed.pace());
        let mut bar = Bar {
            hwnd,
            monitor: mon.clone(),
            visual,
            parts: DockParts::default(),
            hits: Vec::new(),
            hovered: None,
            lens: Lens::default(),
            scene: None,
            area,
            appbar: None,
            rect: first,
            laid: first,
            dock: None,
            rest: None,
            shrinking: false,
            clipped: None,
            hiding: Hiding::default(),
            tucking: false,
            edge_touched: false,
            right_open: false,
            side,
            thick,
            icons: icon_scale_for(cfg.icon_scale(), thick, style),
            gap,
            hang,
            full,
            top,
            style,
            status_order: resolved_status_order(&cfg.status_order),
            snow: DockSnow::from_cfg(cfg),
            drop_hint: None,
        };
        bar.place(dev)?;
        drop::accept(hwnd);
        Ok(bar)
    }

    /// Takes the dock's strip on its monitor's edge (again after a monitor
    /// change) and puts a drawn dock back in the middle of it.
    pub fn place(&mut self, dev: &RenderDevice) -> Result<()> {
        let s = self.monitor.scale;
        self.area = geometry::reserve_rect(self.monitor.rect, s, self.thick + rest_swell(), self.edge_gap(), self.side);
        let more = (Lens::full(0.0).swell() * s).ceil();
        let snow_pad = self.snow.content_pad_px(s);
        let (mw, mh) = if self.side.is_vertical() { (more, snow_pad) } else { (0.0, more + snow_pad) };
        self.visual.resize_content(dev, self.area.width() as f32 + mw, self.area.height() as f32 + mh)?;
        if self.dock.is_some() {
            self.lens = Lens::default();
            let dock = self.dock_for(self.parts.len, rest_swell());
            self.rest = Some(dock);
            self.jump_to(dock)?;
        }
        Ok(())
    }

    pub(super) fn dock_for(&self, len: f32, swell: f32) -> RectI {
        geometry::dock_rect(self.area, self.monitor.scale, self.thick + swell, self.edge_gap(), self.dock_len(len), self.side, self.top)
    }

    pub(super) fn edge_gap(&self) -> f32 {
        flat_style(self.full, self.gap, self.style).0
    }

    pub(super) fn radius_dip(&self) -> f32 {
        flat_style(self.full, self.gap, self.style).1
    }

    pub(super) fn radius_px(&self) -> f32 {
        self.radius_dip() * self.monitor.scale
    }

    pub(super) fn shoulder(&self) -> f32 {
        if self.hang.is_some() && !self.full { whole_px_dip(SHOULDER, self.monitor.scale) } else { 0.0 }
    }

    pub(super) fn shoulder_px(&self) -> f32 {
        (self.shoulder() * self.monitor.scale).round()
    }

    pub(super) fn dock_len(&self, len: f32) -> f32 {
        len + 2.0 * self.shoulder()
    }

    pub(super) fn body_start(&self) -> (f32, f32) {
        if self.side.is_vertical() { (0.0, self.shoulder()) } else { (self.shoulder(), 0.0) }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        if self.appbar.take().is_some() {
            appbar::remove(self.hwnd);
        }
        drop::refuse(self.hwnd);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
