//! Top quick-prompt bar, URL query prefill, and persistent custom prompt snippets for `AiPanel`.

use std::path::PathBuf;

use crate::clipboard::watch::{self, Payload};
use crate::config::{Rgba, data_dir};
use crate::i18n::tr;
use crate::kept;
use crate::layout::RectF;
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const BAR_H: f32 = 28.0;
const CHIP_H: f32 = 22.0;
const MAX_SNIPPETS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptAction {
    Focus,
    Save,
    Clear,
    Use(usize),
    Remove(usize),
}

#[derive(Default)]
pub(super) struct PromptBar {
    pub input: Field,
    pub snippets: Vec<String>,
    file: Option<PathBuf>,
}

impl PromptBar {
    pub fn load(&mut self) {
        if self.file.is_none() {
            let path = data_dir().join("ai_prompts.json");
            self.snippets = kept::load(&path);
            self.file = Some(path);
        }
    }

    pub fn save_snippet(&mut self) -> bool {
        let text = self.input.text.trim().to_string();
        if text.is_empty() || self.snippets.iter().any(|s| s.eq_ignore_ascii_case(&text)) {
            return false;
        }
        self.snippets.insert(0, text);
        self.snippets.truncate(MAX_SNIPPETS);
        self.persist();
        true
    }

    pub fn remove_snippet(&mut self, idx: usize) {
        if idx < self.snippets.len() {
            self.snippets.remove(idx);
            self.persist();
        }
    }

    fn persist(&self) {
        if let Some(p) = &self.file {
            let _ = kept::save(p, &self.snippets);
        }
    }

    /// Draws the quick-prompt input and any saved snippets, returning the remaining tile grid area.
    pub fn draw(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) -> RectF {
        let theme = p.theme.clone();
        let has_text = !self.input.text.trim().is_empty();
        let btn_area_w = if has_text { 96.0 } else { 0.0 };
        let bar_r = RectF { x: area.x, y: area.y, w: (area.w - btn_area_w).max(80.0), h: BAR_H };
        self.input.draw_bar(p, bar_r, tr("Type a prompt, then pick an AI…"), None);
        hits.push(HitRegion { rect: bar_r, action: Action::AiPrompt(PromptAction::Focus), drag: false });

        if has_text {
            let save_r = RectF { x: bar_r.x + bar_r.w + 6.0, y: area.y, w: 62.0, h: BAR_H };
            p.round_rect(save_r, 8.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45));
            p.text(tr("Save"), save_r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: save_r, action: Action::AiPrompt(PromptAction::Save), drag: false });

            let clr_r = RectF { x: save_r.x + save_r.w + 4.0, y: area.y, w: 24.0, h: BAR_H };
            p.round_rect(clr_r, 8.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14));
            p.icon('\u{E711}', clr_r, 10.0, theme.subtext);
            hits.push(HitRegion { rect: clr_r, action: Action::AiPrompt(PromptAction::Clear), drag: false });
        }

        let mut top = area.y + BAR_H + 8.0;
        if !self.snippets.is_empty() {
            let mut x = area.x;
            for (idx, snip) in self.snippets.iter().enumerate() {
                let preview: String = snip.chars().take(24).collect();
                let st = TextStyle { size: 10.5, weight: 500, color: theme.text, ..TextStyle::default() };
                let tw = p.text_width(&preview, &st).ceil() + 18.0;
                let w = (tw + 16.0).min(area.w * 0.45);
                if x + w > area.x + area.w {
                    break;
                }
                let chip = RectF { x, y: top, w, h: CHIP_H };
                p.round_rect(chip, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
                p.text(&preview, RectF { x: chip.x + 8.0, y: chip.y + 3.0, w: chip.w - 26.0, h: 16.0 }, &st);
                hits.push(HitRegion { rect: RectF { w: chip.w - 18.0, ..chip }, action: Action::AiPrompt(PromptAction::Use(idx)), drag: false });
                let del_r = RectF { x: chip.x + chip.w - 18.0, y: chip.y, w: 18.0, h: CHIP_H };
                p.icon('\u{E711}', del_r, 8.5, theme.subtext);
                hits.push(HitRegion { rect: del_r, action: Action::AiPrompt(PromptAction::Remove(idx)), drag: false });
                x += w + 6.0;
            }
            top += CHIP_H + 8.0;
        }
        RectF { y: top, h: (area.y + area.h - top).max(0.0), ..area }
    }
}

pub(super) fn copy_and_prefill(hwnd: windows::Win32::Foundation::HWND, url: &str, prompt: &str) -> String {
    let q = prompt.trim();
    if q.is_empty() {
        return url.to_string();
    }
    let _ = watch::write(hwnd, Payload::Text(q));
    prefill_url(url, q)
}

pub fn prefill_url(url: &str, prompt: &str) -> String {
    let q = prompt.trim();
    if q.is_empty() {
        return url.to_string();
    }
    let enc = encode_query(q);
    let lower = url.to_ascii_lowercase();
    if lower.contains("chatgpt.com") || lower.contains("chat.openai.com") || lower.contains("grok.com") || lower.contains("copilot.microsoft.com") {
        let base = url.trim_end_matches('/');
        format!("{base}/?q={enc}")
    } else if lower.contains("claude.ai") {
        format!("https://claude.ai/new?q={enc}")
    } else if lower.contains("perplexity.ai") {
        format!("https://www.perplexity.ai/search?q={enc}")
    } else if lower.contains("gemini.google.com") {
        format!("https://gemini.google.com/app?q={enc}")
    } else {
        url.to_string()
    }
}

fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
