//! Setup window interaction, background install/remove workers, folder
//! picker dialog, and surface rendering.

use std::path::PathBuf;

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::CompositionStretch;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, PostMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WM_CLOSE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_SIZE,
};
use windows::core::{HSTRING, Result};

use super::super::install;
use super::render::{H, Hit, Page, W, draw, installed_page, removed_page, theme};
use super::{WM_DONE, WM_LEAVE, Win};
use crate::i18n::tr;
use crate::log;
use crate::settings::window::{aurora, raise};
use crate::ui::painter::draw_on;

pub(super) fn pick_folder(owner: HWND) -> Result<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(&HSTRING::from(tr("Where Valtro goes")))?;
        dialog.Show(Some(owner))?;
        let p = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(p.to_string().unwrap_or_default());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(path)
    }
}

impl Win {
    pub(super) fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => self.layout(),
            WM_DPICHANGED => {
                self.scale = (wparam.0 & 0xFFFF) as f32 / 96.0;
                let r = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout();
            }
            WM_LBUTTONDOWN => match self.hit_at(lparam) {
                Some(Hit::Main) => self.go(),
                Some(Hit::Switch) => self.flip(),
                _ => {}
            },
            WM_KEYDOWN => match VIRTUAL_KEY(wparam.0 as u16) {
                VK_RETURN => self.go(),
                VK_ESCAPE => self.close(),
                _ => return None,
            },
            WM_DONE => {
                if let Ok(page) = self.done.1.try_recv() {
                    self.page = page;
                    self.redraw();
                    raise(self.hwnd);
                }
            }
            WM_CLOSE => self.close(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Not in the middle of the work.
    fn close(&self) {
        if !matches!(self.page, Page::Busy(_)) {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_LEAVE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub(super) fn hit_at(&self, lparam: LPARAM) -> Option<Hit> {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.scale;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.scale;
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }

    pub(super) fn set_folder(&mut self, to: PathBuf) {
        if let Page::Install { dir, .. } = &mut self.page {
            *dir = to;
            self.redraw();
        }
    }

    fn flip(&mut self) {
        match &mut self.page {
            Page::Install { notifications: on, .. } | Page::Remove { data: on, .. } => *on = !*on,
            _ => return,
        }
        self.redraw();
    }

    /// The main button.
    fn go(&mut self) {
        match self.page.clone() {
            Page::Install { dir, notifications } => {
                let busy = if notifications {
                    tr("Installing. Windows asks for your permission for notifications…")
                } else {
                    tr("Installing…")
                };
                self.work(busy, move || installed_page(install::install(&dir, notifications)));
            }
            Page::Remove { dir, data } => {
                self.work(tr("Removing. Windows may ask for your permission…"), move || {
                    removed_page(install::uninstall(&dir, data), data)
                });
            }
            Page::Busy(_) => {}
            Page::Done(..) | Page::Trouble(_) => self.close(),
        }
    }

    fn work(&mut self, busy: &'static str, job: impl FnOnce() -> Page + Send + 'static) {
        self.page = Page::Busy(busy);
        self.redraw();
        let (done, to) = (self.done.0.clone(), self.hwnd.0 as isize);
        crate::net::spawn("setup", move || {
            let _ = done.send(job());
            unsafe {
                let _ = PostMessageW(Some(HWND(to as *mut _)), WM_DONE, WPARAM(0), LPARAM(0));
            }
        });
    }

    pub(super) fn layout(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        if let Err(e) = self.resize(r.right.max(1) as f32, r.bottom.max(1) as f32) {
            log::debug(&format!("setup resize failed: {e}"));
        }
        self.redraw();
    }

    fn resize(&mut self, w: f32, h: f32) -> Result<()> {
        self.surface = self.dev.create_surface(w, h)?;
        let brush = self.dev.compositor.CreateSurfaceBrushWithSurface(&self.surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        self.content.SetBrush(&brush)?;
        self.content.SetSize(Vector2 { x: w, y: h })
    }

    fn redraw(&mut self) {
        let mut hits = Vec::new();
        let blur = crate::render::transparency_enabled();
        let res = draw_on(&self.surface, &self.dev.dwrite, &self.text, &theme(), self.scale, |p| {
            if !blur {
                aurora(p, W, H);
            }
            draw(p, &self.page, &mut hits);
        });
        if let Err(e) = res {
            log::debug(&format!("setup draw failed: {e}"));
        }
        self.hits = hits;
    }
}
