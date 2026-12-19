//! DirectWrite-backed multiline editable text box with selection, clipboard, and auto-scroll.

#[cfg(test)]
mod tests;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectWrite::{DWRITE_HIT_TEST_METRICS, IDWriteTextLayout};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RIGHT,
    VK_SHIFT, VK_UP,
};
use windows::core::BOOL;

use super::edit::{Text, from_utf16, to_utf16};
use super::field::Keyboard;
use crate::clipboard::watch::{self, Payload};
use crate::config::Rgba;
use crate::layout::RectF;
use crate::log;
use crate::ui::painter::{Painter, TextStyle};

const WHEEL_STEP: f32 = 48.0;
const CARET_W: f32 = 1.5;
const MAX_LINES: usize = 64;

const CTRL_A: char = '\u{1}';
const CTRL_C: char = '\u{3}';
const CTRL_V: char = '\u{16}';
const CTRL_X: char = '\u{18}';
const CTRL_Z: char = '\u{1a}';
const CTRL_BACKSPACE: char = '\u{7f}';

/// Multi-line text editor widget integrated with DirectWrite hit-testing and Win32 clipboard.
#[derive(Default)]
pub struct TextBox {
    pub(crate) text: Text,
    pub keys: Keyboard,
    area: RectF,
    lines: Option<IDWriteTextLayout>,
    pub(crate) scroll: f32,
    follow: bool,
    column: Option<f32>,
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0.into()) < 0 }
}

pub(crate) fn into_view(scroll: f32, top: f32, bottom: f32, h: f32) -> f32 {
    scroll.max(bottom - h).min(top).max(0.0)
}

impl TextBox {
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    pub fn set(&mut self, text: &str) {
        self.text = Text::new(text);
        self.lines = None;
        self.scroll = 0.0;
        self.moved();
    }

    fn moved(&mut self) {
        self.follow = true;
        self.column = None;
    }

    pub(crate) fn caret(&self) -> Option<(f32, f32, f32)> {
        let lines = self.lines.as_ref()?;
        let (mut x, mut y, mut m) = (0f32, 0f32, DWRITE_HIT_TEST_METRICS::default());
        unsafe { lines.HitTestTextPosition(to_utf16(self.text(), self.text.caret()), false, &mut x, &mut y, &mut m).ok()? };
        Some((x, y, m.height))
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        let lines = self.lines.as_ref()?;
        let (mut after, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { lines.HitTestPoint(x, y, &mut after, &mut inside, &mut m).ok()? };
        Some(from_utf16(self.text(), m.textPosition + if after.as_bool() { m.length } else { 0 }))
    }

    pub fn press(&mut self, x: f32, y: f32) -> bool {
        if !self.area.contains(x, y) {
            return false;
        }
        self.point(x, y, held(VK_SHIFT) && self.keys.has_keyboard());
        true
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        self.point(x, y, true);
    }

    fn point(&mut self, x: f32, y: f32, select: bool) {
        if let Some(at) = self.at(x - self.area.x, y - self.area.y + self.scroll) {
            self.text.go_to(at, select);
            self.moved();
        }
    }

    pub(crate) fn step(&mut self, down: bool, select: bool) {
        let Some((x, y, h)) = self.caret() else { return };
        let column = self.column.unwrap_or(x);
        let to = if down { y + h * 1.5 } else { y - h * 0.5 };
        let edge = if down { self.text().len() } else { 0 };
        let at = if to < 0.0 { Some(edge) } else { self.at(column, to) };
        let last = down && self.height().is_some_and(|all| to > all);
        self.text.go_to(if last { edge } else { at.unwrap_or(edge) }, select);
        self.follow = true;
        self.column = Some(column);
    }

    fn height(&self) -> Option<f32> {
        let mut m = Default::default();
        unsafe { self.lines.as_ref()?.GetMetrics(&mut m).ok()? };
        Some(m.height)
    }

    pub(crate) fn line_end(&mut self, end: bool, select: bool) {
        let Some((_, y, h)) = self.caret() else { return };
        if let Some(at) = self.at(if end { self.area.w * 4.0 } else { -1.0 }, y + h / 2.0) {
            self.text.go_to(at, select);
            self.moved();
        }
    }

    pub fn on_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let (word, select) = (held(VK_CONTROL), held(VK_SHIFT));
        match key {
            VK_LEFT => self.text.left(word, select),
            VK_RIGHT => self.text.right(word, select),
            VK_DELETE => self.text.delete(word),
            VK_HOME if word => self.text.go_to(0, select),
            VK_END if word => self.text.go_to(self.text().len(), select),
            VK_UP | VK_DOWN => {
                self.step(key == VK_DOWN, select);
                return true;
            }
            VK_HOME | VK_END => {
                self.line_end(key == VK_END, select);
                return true;
            }
            _ => return false,
        }
        self.moved();
        true
    }

    pub fn on_char(&mut self, c: char, hwnd: HWND) {
        match c {
            '\r' | '\n' => self.text.type_char('\n'),
            '\u{8}' => self.text.backspace(false),
            CTRL_BACKSPACE => self.text.backspace(true),
            CTRL_A => self.text.select_all(),
            CTRL_C => self.copy(hwnd),
            CTRL_X => {
                self.copy(hwnd);
                if !self.text.selection().is_empty() {
                    self.text.backspace(false);
                }
            }
            CTRL_V => {
                if let Some(t) = watch::read_text(hwnd) {
                    self.text.insert(&t);
                }
            }
            CTRL_Z => {
                self.text.undo();
            }
            '\t' => self.text.type_char('\t'),
            c if c.is_control() => return,
            c => self.text.type_char(c),
        }
        self.moved();
    }

    fn copy(&self, hwnd: HWND) {
        if self.text.selection().is_empty() {
            return;
        }
        if let Err(e) = watch::write(hwnd, Payload::Text(&self.text.selected().replace('\n', "\r\n"))) {
            log::debug(&format!("copying from a note failed: {e}"));
        }
    }

    pub fn on_wheel(&mut self, delta: i32) {
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
    }

    pub fn draw(&mut self, p: &mut Painter, r: RectF, hint: &str, size: f32) {
        let theme = p.theme.clone();
        let st = TextStyle { size, color: theme.text, ..TextStyle::default() };
        self.area = r;
        self.lines = p.lines(self.text(), r.w, &st);
        let Some(lines) = self.lines.clone() else { return };
        let caret = self.caret();
        if let Some((_, y, h)) = caret.filter(|_| std::mem::take(&mut self.follow)) {
            self.scroll = into_view(self.scroll, y, y + h, r.h);
        }
        self.scroll = self.scroll.min(self.height().unwrap_or(0.0) - r.h).max(0.0);
        p.push_clip(r);
        let origin = (r.x, r.y - self.scroll);
        if self.keys.active() {
            for s in self.selected_lines(&lines, origin) {
                p.round_rect(s, 2.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x55));
            }
        }
        p.draw_lines(&lines, origin.0, origin.1, theme.text);
        if let Some((x, y, h)) = caret.filter(|_| self.keys.active()) {
            let x = (origin.0 + x).min(r.x + r.w - CARET_W);
            p.round_rect(RectF { x, y: origin.1 + y, w: CARET_W, h }, CARET_W / 2.0, theme.text);
        }
        p.pop_clip();
        if self.text().is_empty() && !self.keys.active() {
            p.text(hint, RectF { h: size * 1.4, ..r }, &TextStyle { color: theme.subtext, ..st });
        }
    }

    fn selected_lines(&self, lines: &IDWriteTextLayout, (x, y): (f32, f32)) -> Vec<RectF> {
        let s = self.text.selection();
        if s.is_empty() {
            return Vec::new();
        }
        let (from, to) = (to_utf16(self.text(), s.start), to_utf16(self.text(), s.end));
        let mut found = vec![DWRITE_HIT_TEST_METRICS::default(); MAX_LINES];
        let mut n = 0;
        let _ = unsafe { lines.HitTestTextRange(from, to - from, x, y, Some(&mut found), &mut n) };
        found.iter().take((n as usize).min(MAX_LINES)).map(|m| RectF { x: m.left, y: m.top, w: m.width.max(3.0), h: m.height }).collect()
    }
}
