//! Dock window positioning, glass shape springing, region clipping, and
//! auto-hide slide/tuck transitions.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos,
};
use windows::core::Result;

use super::types::STRIP_PX;
use super::window::{Bar, ZERO, contains, edge_of, offset_in, region_in, settles_in, size_of_rect};
use crate::layout::RectI;
use crate::log;
use crate::render::device::RenderDevice;
use crate::taskbar::geometry::Side;
use crate::taskbar::hide::{self, Place};
use crate::taskbar::lens::Lens;

impl Bar {
    /// Moves the window to the dock's place `r`: a strip along the screen's
    /// edge while the dock is tucked away, and unseen while it is gone.
    pub(super) fn set_window(&mut self, r: RectI) -> Result<()> {
        let place = self.hiding.place();
        let r = if place == Place::Tucked {
            hide::strip_rect(r, self.monitor.rect, STRIP_PX, self.side)
        } else {
            self.padded_window(r)
        };
        self.rect = r;
        let show = if place == Place::Gone { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW };
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE | show)? };
        self.clip(None);
        Ok(())
    }

    /// Lets the window take the pointer on `dock` only (or on all of it).
    pub(super) fn clip(&mut self, dock: Option<RectI>) {
        if self.clipped == dock {
            return;
        }
        self.clipped = dock;
        unsafe {
            let region = dock.map(|d| region_in(self.padded_window(d), self.rect)).map(|r| CreateRectRgn(r.left, r.top, r.right, r.bottom));
            if SetWindowRgn(self.hwnd, region, true) == 0 {
                log::debug("taskbar region failed");
            }
        }
    }

    /// Puts the glass on `dock` at once, the window staying where it is when
    /// it has room (see `settles_in`).
    pub(super) fn settle(&mut self, dock: RectI) -> Result<()> {
        if !settles_in(self.rect, self.padded_window(dock), self.hiding.place()) {
            return self.jump_to(dock);
        }
        self.dock = Some(dock);
        self.shrinking = false;
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, self.hang, sh, false)?;
        self.clip(Some(dock));
        Ok(())
    }

    /// A tucked dock's strip goes above other topmost windows again: one of
    /// them over it would take the pointer that calls the dock.
    pub fn raise_strip(&self) {
        if self.hiding.place() == Place::Tucked && !crate::monitors::game_holds_screen() {
            unsafe {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Where the dock is when out and the pointer elsewhere (physical px);
    /// `None` until drawn.
    pub fn dock(&self) -> Option<RectI> {
        self.rest
    }

    pub(in crate::taskbar) fn keep_open_strip(&self) -> RectI {
        hide::keep_open_strip(self.dock.unwrap_or(self.rect), self.monitor.rect, STRIP_PX, self.side)
    }

    /// Where the pointer calls a tucked dock.
    pub fn strip(&self) -> RectI {
        hide::strip_rect(self.dock.unwrap_or(self.rect), self.monitor.rect, STRIP_PX, self.side)
    }

    /// From its place to just past its edge (px).
    fn way_out(&self) -> Vector2 {
        let t = ((self.thick + self.edge_gap()) * self.monitor.scale).ceil();
        match self.side {
            Side::Left => Vector2 { x: -t, y: 0.0 },
            Side::Right => Vector2 { x: t, y: 0.0 },
            Side::Top => Vector2 { x: 0.0, y: -t },
            Side::Bottom => Vector2 { x: 0.0, y: t },
        }
    }

    /// Back to its full window, the dock itself still past the edge. Draw
    /// it, then `slide_in`.
    pub fn open_up(&mut self) -> Result<()> {
        self.tucking = false;
        self.dock.map_or(Ok(()), |d| self.jump_to(d))
    }

    pub fn slide_in(&self) -> Result<()> {
        self.visual.slide(ZERO, 1.0, false)
    }

    /// Off to where `hiding` says, coming from `was`.
    pub fn put_away(&mut self, was: Place) -> Result<()> {
        self.lens = Lens::default();
        if let Some(rest) = self.rest.filter(|r| self.dock.is_some_and(|d| d != *r)) {
            self.jump_to(rest)?;
        }
        let slides = was == Place::Out && self.hiding.place() == Place::Tucked;
        self.tucking = slides;
        self.visual.slide(self.way_out(), 0.0, slides)?;
        match self.dock {
            Some(d) if !slides => self.set_window(d),
            _ => Ok(()),
        }
    }

    /// Puts the window and the glass on `dock` at once.
    pub(super) fn jump_to(&mut self, dock: RectI) -> Result<()> {
        self.dock = Some(dock);
        self.shrinking = false;
        self.set_window(dock)?;
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, self.hang, sh, false)
    }

    /// Springs the dock to `dock`.
    pub(super) fn spring_to(&mut self, dock: RectI) -> Result<()> {
        let Some(old) = self.dock else { return self.jump_to(dock) };
        if old == dock {
            return Ok(());
        }
        self.dock = Some(dock);
        let (r, hang, sh) = (self.radius_px(), self.hang, self.shoulder_px());
        let padded = self.padded_window(dock);
        if contains(self.rect, padded) {
            self.shrinking = true;
            self.clip(None);
            return self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, hang, sh, true);
        }
        self.shrinking = false;
        self.visual.set_shape(size_of_rect(old), offset_in(old, padded), r, hang, sh, false)?;
        self.set_window(dock)?;
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, hang, sh, true)
    }

    /// After a shrink's animation: the window follows the dock. Returns
    /// whether it moved (and so needs a redraw).
    pub fn finish_shrink(&mut self) -> Result<bool> {
        if std::mem::take(&mut self.tucking) {
            self.shrinking = false;
            return self.dock.map_or(Ok(false), |d| self.jump_to(d).map(|_| false));
        }
        if !std::mem::take(&mut self.shrinking) {
            return Ok(false);
        }
        let Some(dock) = self.dock else { return Ok(false) };
        self.settle(dock)?;
        Ok(true)
    }

    /// Switches the bar to `side` (e.g. temporarily opening vertically on the right).
    pub fn set_side(&mut self, dev: &RenderDevice, side: Side) -> Result<()> {
        if self.side == side {
            return Ok(());
        }
        self.side = side;
        if self.hang.is_some() {
            self.hang = Some(edge_of(side));
        }
        self.place(dev)
    }

    pub(super) fn padded_window(&self, dock: RectI) -> RectI {
        self.snow.padded_window(dock, self.monitor.rect, self.monitor.scale)
    }

    pub(in crate::taskbar) fn set_snow_hover(&mut self, x_px: Option<i32>) {
        self.snow.hover_x = if self.side.is_vertical() {
            None
        } else {
            x_px.map(|px| (px - self.dock.map_or(0, |d| d.left - self.rect.left)) as f32 / self.monitor.scale)
        };
    }
}
