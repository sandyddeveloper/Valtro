//! The multi-window list flyout, flyout message routing, fade-out lifecycle,
//! and taskbar minimise target tracking.

use windows::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, SHELLHOOKINFO, SetTimer, WM_CAPTURECHANGED, WM_CLOSE, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER,
};

use super::{CLOSE_SIZE, GLYPH_CLOSE, MAX_ROWS, OpenFlyout, ROW_INDENT, ROW_TEXT, now_ms};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::taskbar::bar::BarHit;
use crate::taskbar::flyout::{self, Flyout, FlyoutKind, RowHit};
use crate::taskbar::{Host, TIMER_FADE, TIMER_TRAY_MENU, WM_MOUSELEAVE, point, winwatch};
use crate::ui::painter::{Align, TextStyle};

impl Host {
    fn group_windows(&self, key: &str) -> Vec<isize> {
        self.tasks.groups().iter().find(|g| g.key == key).map(|g| g.windows.iter().take(MAX_ROWS).copied().collect()).unwrap_or_default()
    }

    /// A click on an app with several windows: opens its list, or closes it
    /// when it's already open (or only just closed).
    pub(super) fn toggle_windows_flyout(&mut self, i: usize, key: &str, anchor: RectI) {
        let kind = FlyoutKind::Windows(key.to_string());
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if flyout::should_reopen(last, &kind, now_ms()) {
            self.show_windows_flyout(i, key, anchor);
        }
    }

    /// Opens (or replaces) the windows list of app `key`.
    fn show_windows_flyout(&mut self, i: usize, key: &str, anchor: RectI) {
        let rows = self.group_windows(key);
        if rows.is_empty() {
            self.close_flyout();
            return;
        }
        let size = (flyout::LIST_W, flyout::list_height(rows.len()));
        let kind = FlyoutKind::Windows(key.to_string());
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.bars[i].side, size) {
            Ok(f) => {
                let open = OpenFlyout { flyout: f, bar: i, anchor, rows, items: Vec::new(), menu_width: flyout::MENU_W, hover: None, tracking: false, tray: Vec::new() };
                self.draw_windows_flyout(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar flyout failed: {e}")),
        }
    }

    fn draw_windows_flyout(&self, f: &OpenFlyout) {
        let rows = flyout::row_rects(f.rows.len(), flyout::LIST_W);
        let active = self.tasks.active();
        let items: Vec<(String, bool)> =
            f.rows.iter().map(|h| (self.tasks.window(*h).map(|w| w.title.clone()).unwrap_or_default(), Some(*h) == active)).collect();
        let theme = &self.theme;
        let res = f.flyout.draw(&self.dev, &self.text, theme, |p| {
            for (r, (title, front)) in rows.iter().zip(&items) {
                let st = TextStyle {
                    size: ROW_TEXT,
                    weight: if *front { 600 } else { 400 },
                    color: theme.text,
                    align: Align::Left,
                    ..TextStyle::default()
                };
                let text = RectF { x: r.x + ROW_INDENT, w: r.w - ROW_INDENT - flyout::CLOSE_W, ..*r };
                p.text(if title.is_empty() { tr("Untitled window") } else { title }, text, &st);
                let close = RectF { x: r.x + r.w - flyout::CLOSE_W, w: flyout::CLOSE_W, ..*r };
                p.icon(GLYPH_CLOSE, close, CLOSE_SIZE, theme.subtext);
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar flyout draw failed: {e}"));
        }
    }

    /// Keeps an open windows list in step with the app's windows.
    pub(in crate::taskbar) fn refresh_flyout(&mut self) {
        let Some(f) = &self.flyout else { return };
        let FlyoutKind::Windows(key) = &f.flyout.kind else { return };
        let rows = self.group_windows(key);
        if rows == f.rows {
            self.draw_windows_flyout(f);
        } else if rows.len() < 2 {
            // Nothing left to choose between.
            self.close_flyout();
        } else {
            let (i, anchor, key) = (f.bar, f.anchor, key.clone());
            self.show_windows_flyout(i, &key, anchor);
        }
    }

    /// Puts `open` up in place of any flyout showing (which fades away).
    pub(in crate::taskbar) fn replace_flyout(&mut self, open: OpenFlyout) {
        if let Some(old) = self.flyout.replace(open) {
            self.fade(old.flyout);
        }
    }

    /// Closes the flyout, remembering it so a click on its button right
    /// after doesn't reopen it.
    pub(in crate::taskbar) fn close_flyout(&mut self) {
        if let Some(f) = self.flyout.take() {
            let was_tray = f.is_overflow();
            let bar = f.bar;
            self.last_close = Some((f.flyout.kind.clone(), bar, now_ms()));
            self.fade(f.flyout);
            // The "^" points back into the screen.
            if was_tray && bar < self.bars.len() {
                self.redraw(bar);
            }
        }
    }

    /// Lets a closed flyout shrink and fade before its window goes.
    fn fade(&mut self, f: Flyout) {
        f.fade_out();
        self.fading.push(f);
        if let Some(b) = self.bars.first() {
            unsafe {
                SetTimer(Some(b.hwnd), TIMER_FADE, flyout::FADE_MS, None);
            }
        }
    }

    /// The fade is over: the closed flyouts' windows go.
    pub(in crate::taskbar) fn drop_faded(&mut self) {
        self.fading.clear();
        if let Some(b) = self.bars.first() {
            unsafe {
                let _ = KillTimer(Some(b.hwnd), TIMER_FADE);
            }
        }
    }

    /// Messages for the open flyout's window.
    pub(in crate::taskbar) fn on_flyout(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let overflow = self.flyout.as_ref().is_some_and(OpenFlyout::is_overflow);
        let icon_at = |f: &OpenFlyout| {
            let (px, py) = point(lp);
            let (x, y) = f.flyout.to_dip(px, py);
            match f.hit(x, y) {
                Some((RowHit::Open(k), _)) => Some(k),
                _ => None,
            }
        };
        match msg {
            WM_LBUTTONDOWN if overflow => {
                let icon = self.flyout.as_ref().and_then(icon_at);
                self.flyout_press(icon, point(lp));
            }
            WM_MOUSEMOVE if overflow && wp.0 & MK_LBUTTON.0 as usize != 0 && self.flyout_press.is_some() => {
                let f = self.flyout.as_ref()?;
                let (hwnd, over) = (f.flyout.hwnd, icon_at(f));
                self.flyout_drag(hwnd, point(lp), over);
            }
            // The end of a drag isn't a click.
            WM_LBUTTONUP if overflow && self.flyout_release() => {}
            WM_CAPTURECHANGED if overflow => {
                self.flyout_release();
            }
            WM_MOUSEMOVE => self.on_flyout_move(lp)?,
            WM_MOUSELEAVE => {
                let f = self.flyout.as_mut()?;
                f.tracking = false;
                if f.hover.take().is_some() {
                    f.flyout.show_hover(None, &self.theme);
                }
            }
            WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP if self.flyout.as_ref().is_some_and(OpenFlyout::is_overflow) => {
                self.overflow_click(msg, lp);
            }
            WM_LBUTTONUP => return self.on_flyout_click(lp),
            WM_CLOSE => self.on_flyout_left(),
            WM_TIMER if wp.0 == TIMER_TRAY_MENU => self.on_tray_menu_timer(),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    fn on_flyout_move(&mut self, lp: LPARAM) -> Option<()> {
        self.flyout_press = None;
        let f = self.flyout.as_mut()?;
        let (px, py) = point(lp);
        let (x, y) = f.flyout.to_dip(px, py);
        let found = f.hit(x, y);
        let hit = found.map(|(h, _)| h);
        if !f.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: f.flyout.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut t);
            }
            f.tracking = true;
        }
        if hit != f.hover {
            f.hover = hit;
            f.flyout.show_hover(found.map(|(_, r)| r), &self.theme);
        }
        Some(())
    }

    fn on_flyout_click(&mut self, lp: LPARAM) -> Option<LRESULT> {
        let f = self.flyout.as_ref()?;
        let (px, py) = point(lp);
        let (x, y) = f.flyout.to_dip(px, py);
        let hit = f.hit(x, y).map(|(h, _)| h);
        if f.is_menu() {
            if let Some(RowHit::Open(k)) = hit
                && let Some(cmd) = f.items.get(k).and_then(|it| it.cmd.clone())
            {
                let bar = f.bar;
                self.close_flyout();
                self.run_menu(bar, cmd);
            }
            return Some(LRESULT(0));
        }
        match hit {
            Some(RowHit::Open(r)) => {
                // Activate first, while the flyout still holds the focus.
                winwatch::activate(f.rows[r]);
                self.close_flyout();
            }
            Some(RowHit::Close(r)) => winwatch::close(f.rows[r]),
            None => {}
        }
        Some(LRESULT(0))
    }

    /// `HSHELL_GETMINRECT`: a window is minimising; it animates into its
    /// app's button on the first dock (or into "more").
    pub(in crate::taskbar) fn min_rect(&self, lp: isize) -> LRESULT {
        let info = lp as *mut SHELLHOOKINFO;
        if info.is_null() {
            return LRESULT(0);
        }
        // SAFETY: for HSHELL_GETMINRECT, lParam is a SHELLHOOKINFO Windows
        // keeps alive for this call.
        let hwnd = unsafe { (*info).hwnd.0 as isize };
        let Some(bar) = self.bars.first() else { return LRESULT(0) };
        let Some(g) = self.tasks.group_of(hwnd) else { return LRESULT(0) };
        let part = if g < bar.shown_tasks() { BarHit::Task(g) } else { BarHit::More };
        let Some(r) = bar.part_on_screen(part) else { return LRESULT(0) };
        unsafe {
            (*info).rc = RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        }
        LRESULT(1)
    }

    /// Whether `h` is one of our own windows (their activation isn't a
    /// window change for the dock).
    pub(in crate::taskbar) fn is_ours(&self, h: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd.0 as isize == h)
            || self.peek.as_ref().is_some_and(|p| p.hwnd.0 as isize == h)
            || self.flyout.as_ref().is_some_and(|f| f.flyout.hwnd.0 as isize == h)
            || self.fading.iter().any(|f| f.hwnd.0 as isize == h)
    }
}
