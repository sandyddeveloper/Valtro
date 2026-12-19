//! Single-line text field and foreground keyboard focus handover controller.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::layout::RectF;
use crate::ui::painter::{Painter, TextStyle};

pub const MAX_TEXT: usize = 64;
const CTRL_A: char = '\u{1}';
const CARET_H: f32 = 14.0;

/// Manages temporary keyboard focus acquisition and restoration for island text inputs.
#[derive(Default)]
pub struct Keyboard {
    active: bool,
    prev: Option<isize>,
    own: isize,
}

impl Keyboard {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn focus(&mut self, hwnd: HWND) {
        if self.has_keyboard() {
            return;
        }
        self.active = true;
        self.own = hwnd.0 as isize;
        let prev = unsafe { GetForegroundWindow() };
        if prev != hwnd {
            self.prev = Some(prev.0 as isize);
        }
        unsafe { let _ = SetForegroundWindow(hwnd); }
    }

    pub fn has_keyboard(&self) -> bool {
        self.active && unsafe { GetForegroundWindow() }.0 as isize == self.own
    }

    pub fn let_go(&mut self) {
        self.active = false;
        self.prev = None;
    }

    pub fn release(&mut self) {
        let ours = self.has_keyboard();
        self.active = false;
        if let Some(h) = self.prev.take().filter(|_| ours) {
            unsafe { let _ = SetForegroundWindow(HWND(h as *mut _)); }
        }
    }
}

/// Encapsulates a single-line editable input field with Ctrl+A select-all and scrolling overflow.
#[derive(Default)]
pub struct Field {
    pub text: String,
    keys: Keyboard,
    selected: bool,
}

impl Field {
    #[cfg(test)]
    pub fn typed(text: &str) -> Field {
        Field { text: text.into(), keys: Keyboard { active: true, ..Keyboard::default() }, selected: false }
    }

    pub fn active(&self) -> bool { self.keys.active() }
    pub fn focus(&mut self, hwnd: HWND) { self.keys.focus(hwnd); }
    pub fn has_keyboard(&self) -> bool { self.keys.has_keyboard() }
    pub fn let_go(&mut self) { self.keys.let_go(); }
    pub fn release(&mut self) { self.keys.release(); }

    pub fn type_char(&mut self, c: char) {
        if c == CTRL_A {
            self.selected = !self.text.is_empty();
            return;
        }
        let was = std::mem::take(&mut self.selected);
        self.text = match c {
            '\u{8}' if was => String::new(),
            c if was && !c.is_control() => edited("", c),
            c => edited(&self.text, c),
        };
    }

    pub fn all_selected(&self) -> bool {
        self.selected && !self.text.is_empty()
    }

    pub fn draw(&self, p: &mut Painter, r: RectF, hint: &str, size: f32) {
        let hinting = self.text.is_empty() && !self.active();
        let (text, color) = if hinting { (hint, p.theme.subtext) } else { (self.text.as_str(), p.theme.text) };
        let st = TextStyle { size, color, ..TextStyle::default() };
        let tw = p.text_width(text, &st).ceil();
        let over = if self.active() { (tw + 3.0 - r.w).max(0.0) } else { 0.0 };
        if self.active() && self.all_selected() {
            let a = p.theme.accent;
            let mark = RectF { x: r.x - 2.0, y: r.y + (r.h - CARET_H - 4.0) / 2.0, w: (tw + 4.0).min(r.w + 2.0), h: CARET_H + 4.0 };
            p.round_rect(mark, 3.0, crate::config::Rgba(a.0, a.1, a.2, 0x70));
        }
        if over > 0.0 {
            p.push_clip(r);
            p.text(text, RectF { x: r.x - over, w: tw + 2.0, ..r }, &st);
            p.pop_clip();
        } else {
            p.text(text, r, &st);
        }
        if self.active() {
            let x = caret_x(r.x, r.w, tw);
            p.round_rect(RectF { x, y: r.y + (r.h - CARET_H) / 2.0, w: 1.5, h: CARET_H }, 0.75, p.theme.text);
        }
    }

    /// Draws a frosted pill input box around this field with an optional leading Fluent glyph.
    pub fn draw_bar(&self, p: &mut Painter, bar: RectF, hint: &str, glyph: Option<char>) {
        let t = p.theme.text;
        let bg = crate::config::Rgba(t.0, t.1, t.2, if self.active() { 0x20 } else { 0x14 });
        p.round_rect(bar, (bar.h / 2.0).min(10.0), bg);
        if let Some(g) = glyph {
            p.icon(g, RectF { x: bar.x + 6.0, w: 24.0, ..bar }, (bar.h * 0.45).clamp(11.0, 14.0), p.theme.subtext);
        }
        let pad_l = if glyph.is_some() { 32.0 } else { 10.0 };
        let inner = RectF { x: bar.x + pad_l, w: (bar.w - pad_l - 8.0).max(16.0), ..bar };
        self.draw(p, inner, hint, (bar.h * 0.45).clamp(11.5, 13.5));
    }
}

fn edited(text: &str, c: char) -> String {
    match c {
        '\u{8}' => {
            let mut s = text.to_string();
            s.pop();
            s
        }
        '\u{1b}' => String::new(),
        c if c.is_control() || text.chars().count() >= MAX_TEXT => text.to_string(),
        c => format!("{text}{c}"),
    }
}

fn caret_x(field_x: f32, field_w: f32, text_w: f32) -> f32 {
    field_x + text_w.min(field_w - 2.0) + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_sits_after_the_text_and_never_past_the_field() {
        assert_eq!(caret_x(100.0, 80.0, 0.0), 101.0);
        assert_eq!(caret_x(100.0, 80.0, 30.0), 131.0);
        assert_eq!(caret_x(100.0, 80.0, 500.0), 179.0);
    }

    #[test]
    fn typing_edits_the_text() {
        assert_eq!(edited("ab", 'c'), "abc");
        assert_eq!(edited("abc", '\u{8}'), "ab");
        assert_eq!(edited("", '\u{8}'), "");
        assert_eq!(edited("abc", '\u{1b}'), "");
        assert_eq!(edited("ab", '\r'), "ab");
        assert_eq!(edited("ab", 'é'), "abé");
        let long = "x".repeat(MAX_TEXT);
        assert_eq!(edited(&long, 'y'), long);
    }

    #[test]
    fn ctrl_a_selects_everything_and_the_next_key_replaces_it() {
        let mut f = Field::typed("chrome");
        f.type_char(CTRL_A);
        assert!(f.all_selected() && f.text == "chrome");
        f.type_char('x');
        assert!(!f.all_selected() && f.text == "x");
        f.type_char(CTRL_A);
        f.type_char('\u{8}');
        assert_eq!(f.text, "");
        f.type_char(CTRL_A);
        assert!(!f.all_selected());
    }
}
