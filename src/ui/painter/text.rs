//! DirectWrite text formatting, measuring, multiline layout, icons, and RTL detection.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::{D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use super::{Align, Family, Painter, TextCache, TextStyle, d2d_rect};
use crate::config::Rgba;
use crate::i18n::Lang;
use crate::layout::RectF;

/// Global UI text size percentage (`90..=135`), stored as `f32::to_bits`.
static TEXT_SCALE_PCT: AtomicU32 = AtomicU32::new(100.0f32.to_bits());

/// Updates the global UI text scaling factor applied to `Text` and `Mono` runs.
pub fn set_text_scale(percent: f32) {
    let clamped = percent.clamp(90.0, 135.0);
    TEXT_SCALE_PCT.store(clamped.to_bits(), Ordering::Relaxed);
}

pub fn text_scale() -> f32 {
    f32::from_bits(TEXT_SCALE_PCT.load(Ordering::Relaxed)).clamp(90.0, 135.0) / 100.0
}

fn has_font(dwrite: &IDWriteFactory, name: PCWSTR) -> bool {
    unsafe {
        let mut coll = None;
        if dwrite.GetSystemFontCollection(&mut coll, false).is_err() {
            return false;
        }
        let Some(coll) = coll else { return false };
        let mut idx = 0;
        let mut exists = BOOL::default();
        coll.FindFamilyName(name, &mut idx, &mut exists).is_ok() && exists.as_bool()
    }
}

fn text_family(dwrite: &IDWriteFactory) -> PCWSTR {
    static HAS_VAR: OnceLock<bool> = OnceLock::new();
    if *HAS_VAR.get_or_init(|| has_font(dwrite, w!("Segoe UI Variable Text"))) {
        w!("Segoe UI Variable Text")
    } else {
        w!("Segoe UI")
    }
}

fn icon_family(dwrite: &IDWriteFactory) -> PCWSTR {
    static HAS_FLUENT: OnceLock<bool> = OnceLock::new();
    if *HAS_FLUENT.get_or_init(|| has_font(dwrite, w!("Segoe Fluent Icons"))) {
        w!("Segoe Fluent Icons")
    } else {
        w!("Segoe MDL2 Assets")
    }
}

impl TextCache {
    pub(crate) fn format(
        &self,
        dwrite: &IDWriteFactory,
        size: f32,
        weight: u16,
        fam: Family,
        align: Align,
        single: bool,
        rtl: bool,
    ) -> Option<IDWriteTextFormat> {
        let lang = crate::i18n::current();
        let key = ((size * 10.0) as u32, weight, fam, align, single, lang, rtl);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        if self.formats.borrow().len() >= 96 {
            self.formats.borrow_mut().clear();
        }
        let family = match fam {
            Family::Text => text_family(dwrite),
            Family::Icon => icon_family(dwrite),
            Family::Mono => w!("Consolas"),
        };
        unsafe {
            let f = dwrite
                .CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT(weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    &HSTRING::from(lang.locale()),
                )
                .ok()?;
            if rtl {
                let _ = f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
            }
            let _ = f.SetTextAlignment(match (align, rtl) {
                (Align::Left, false) | (Align::Right, true) => DWRITE_TEXT_ALIGNMENT_LEADING,
                (Align::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
                (Align::Right, false) | (Align::Left, true) => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if single {
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = dwrite.CreateEllipsisTrimmingSign(&f) {
                    let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                    let _ = f.SetTrimming(&trim, &sign);
                }
            } else {
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    pub fn text_width(&self, dwrite: &IDWriteFactory, s: &str, st: &TextStyle) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        let fam = if st.mono { Family::Mono } else { Family::Text };
        let sz = st.size * text_scale();
        let Some(f) = self.format(dwrite, sz, st.weight, fam, Align::Left, true, false) else {
            return 0.0;
        };
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(layout) = dwrite.CreateTextLayout(&wide, &f, f32::MAX, sz * 2.0) else {
                return 0.0;
            };
            let mut m = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
            match layout.GetMetrics(&mut m) {
                Ok(()) => m.widthIncludingTrailingWhitespace,
                Err(_) => 0.0,
            }
        }
    }
}

impl Painter<'_> {
    pub(crate) fn format(
        &self,
        size: f32,
        weight: u16,
        fam: Family,
        align: Align,
        single: bool,
        rtl: bool,
    ) -> Option<IDWriteTextFormat> {
        self.cache.format(&self.dwrite, size, weight, fam, align, single, rtl)
    }

    pub fn text(&mut self, s: &str, r: RectF, st: &TextStyle) {
        let fam = if st.mono { Family::Mono } else { Family::Text };
        self.draw_string(s, r, st.size, st.weight, fam, st.align, st.ellipsis, st.color);
    }

    pub fn text_width(&self, s: &str, st: &TextStyle) -> f32 {
        self.cache.text_width(&self.dwrite, s, st)
    }

    pub fn lines(&self, s: &str, w: f32, st: &TextStyle) -> Option<IDWriteTextLayout> {
        let f = self.format(st.size, st.weight, Family::Text, Align::Left, false, right_to_left(s))?;
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, &f, w, 0.0).ok()?;
            layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR).ok()?;
            Some(layout)
        }
    }

    pub fn draw_lines(&mut self, lines: &IDWriteTextLayout, x: f32, y: f32, c: Rgba) {
        self.set(c);
        unsafe {
            self.ctx.DrawTextLayout(Vector2 { x, y }, lines, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    pub fn icon(&mut self, glyph: char, r: RectF, size: f32, c: Rgba) {
        let mut buf = [0u8; 4];
        self.draw_string(glyph.encode_utf8(&mut buf), r, size, 400, Family::Icon, Align::Center, true, c);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_string(&mut self, s: &str, r: RectF, size: f32, weight: u16, fam: Family, align: Align, single: bool, c: Rgba) {
        let rtl = fam == Family::Text && right_to_left(s);
        let scaled = if fam == Family::Icon { size } else { size * text_scale() };
        let Some(f) = self.format(scaled, weight, fam, align, single, rtl) else { return };
        self.set(c);
        let wide = HSTRING::from(s);
        unsafe {
            self.ctx.DrawText(&wide, &f, &d2d_rect(r), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

pub(crate) fn right_to_left(s: &str) -> bool {
    reads_rtl(s, crate::i18n::current() == Lang::He)
}

pub(crate) fn reads_rtl(s: &str, hebrew: bool) -> bool {
    let rtl = |c: &char| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}');
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| rtl(&c)) || (hebrew && s.chars().any(|c| rtl(&c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_10_fallback_fonts_exist_in_directwrite() {
        use windows::Win32::Graphics::DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory};
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap() };
        assert!(has_font(&dwrite, w!("Segoe MDL2 Assets")));
        assert!(has_font(&dwrite, w!("Segoe UI")));
        assert!(!has_font(&dwrite, w!("NonExistentValtroFont123")));
    }
}
