//! The notes at the left, the open one at the right, ready to write in.

use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::store::NotesStore;
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, relative_time, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::TextBox;

const LIST_W: f32 = 158.0;
const GAP: f32 = 10.0;
const ROW_H: f32 = 30.0;
const ROW_GAP: f32 = 3.0;
const RADIUS: f32 = 14.0;
const PAD: f32 = 12.0;
const FOOT_H: f32 = 22.0;
const TEXT: f32 = 13.5;
const WHEEL_STEP: f32 = 33.0;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);

const GLYPH_NEW: char = '\u{E710}';
const GLYPH_DELETE: char = '\u{E74D}';
const GLYPH_PIN: char = '\u{E718}';

#[derive(Clone, Debug, PartialEq)]
pub enum NoteAction {
    New,
    Open(usize),
    Pin,
    CopyPinned,
    UnpinPinned,
    /// The open one; only the second click does it.
    Delete,
}

#[derive(Default)]
pub struct NotesPanel {
    pub(super) store: NotesStore,
    pub(super) text: TextBox,
    scroll: f32,
    copied_until: u64,
    /// The list as drawn last, to know what the wheel is over.
    list: RectF,
    over_list: bool,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

impl NotesPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn load(&mut self, file: std::path::PathBuf) {
        let initial = self.store.load(file);
        self.text.set(&initial);
    }

    pub(super) fn open_note(&mut self, i: usize) {
        let text = self.store.select(i);
        self.text.set(&text);
    }

    pub(super) fn written(&mut self) {
        self.store.update_open_text(self.text.text());
    }

    pub(super) fn new_note(&mut self) {
        if let Some(text) = self.store.new_note() {
            self.scroll = 0.0;
            self.text.set(&text);
        }
    }

    pub(super) fn delete(&mut self) {
        if let Some(text) = self.store.delete_open() {
            self.text.set(&text);
        }
    }

    fn draw_list(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let new = RectF { h: ROW_H, ..r };
        p.round_rect(new, ROW_H / 2.0, faint(theme.text, 0x1C));
        p.icon(GLYPH_NEW, RectF { x: new.x + 10.0, w: 16.0, ..new }, 11.0, theme.accent);
        let full = self.store.is_full();
        p.text(
            if full { tr("No more fit") } else { tr("New note") },
            RectF { x: new.x + 34.0, w: new.w - 40.0, ..new },
            &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() },
        );
        hits.push(HitRegion { rect: new, action: Action::Note(NoteAction::New), drag: false });

        let list = RectF { y: r.y + ROW_H + 6.0, h: r.h - ROW_H - 6.0, ..r };
        self.list = list;
        let all = self.store.notes.len() as f32 * (ROW_H + ROW_GAP) - ROW_GAP;
        self.scroll = self.scroll.min(all - list.h).max(0.0);
        crate::ui::scroll::report(list, self.scroll, all, false, WHEEL_STEP);
        p.push_clip(list);
        for (i, n) in self.store.notes.iter().enumerate() {
            let row = RectF { y: list.y + i as f32 * (ROW_H + ROW_GAP) - self.scroll, h: ROW_H, ..list };
            if row.y + row.h <= list.y || row.y >= list.y + list.h {
                continue;
            }
            let on = i == self.store.open;
            if on {
                p.round_rect(row, 9.0, faint(theme.text, 0x1C));
            }
            let color = if on { theme.text } else { theme.subtext };
            p.text(
                n.title(),
                RectF { x: row.x + 12.0, w: row.w - 20.0, ..row },
                &TextStyle { size: 12.5, weight: if on { 600 } else { 400 }, color, ..TextStyle::default() },
            );
            let top = row.y.max(list.y);
            let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
            hits.push(HitRegion { rect: seen, action: Action::Note(NoteAction::Open(i)), drag: false });
        }
        p.pop_clip();
    }

    fn draw_note(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, if self.text.keys.active() { 0x1C } else { 0x12 }));
        let foot = RectF { x: r.x + PAD, y: r.y + r.h - FOOT_H - 6.0, w: r.w - 2.0 * PAD, h: FOOT_H };
        let area = RectF { x: r.x + PAD, y: r.y + PAD - 2.0, w: r.w - 2.0 * PAD, h: foot.y - r.y - PAD - 2.0 };
        self.text.draw(p, area, tr("Write something down…"), TEXT);
        let Some(n) = self.store.open_note() else { return };
        let small = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
        let now = now_unix_ms();
        let words = if now - n.at_ms < 60_000 { tr("Saved just now").to_string() } else { trf("Saved {} ago", &[&relative_time(now, n.at_ms)]) };
        p.text(if self.store.dirty { "…" } else { &words }, RectF { w: foot.w - 134.0, ..foot }, &small);
        let pin_r = RectF { x: foot.x + foot.w - 48.0, w: 24.0, ..foot };
        p.icon(GLYPH_PIN, pin_r, 11.5, if n.pinned { theme.accent } else { theme.subtext });
        hits.push(HitRegion { rect: pin_r, action: Action::Note(NoteAction::Pin), drag: false });
        let bin = if clear_confirmed(self.store.delete_armed, tick_ms()) {
            let b = RectF { x: foot.x + foot.w - 100.0, w: 100.0, ..foot };
            p.round_rect(b, b.h / 2.0, faint(DANGER, 0x33));
            p.text(tr("Delete it?"), b, &TextStyle { weight: 600, color: DANGER, align: Align::Center, ..small });
            b
        } else {
            let b = RectF { x: foot.x + foot.w - 20.0, w: 24.0, ..foot };
            p.icon(GLYPH_DELETE, b, 12.0, theme.subtext);
            b
        };
        hits.push(HitRegion { rect: bin, action: Action::Note(NoteAction::Delete), drag: false });
    }
}

impl Panel for NotesPanel {
    fn id(&self) -> PanelId {
        PanelId::Notes
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        if self.store.file.is_none() {
            self.load(data_dir().join("notes.json"));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.text.keys.release();
        self.written();
        self.store.save(true);
        let text = self.store.tidy_preserving_open();
        self.text.set(&text);
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.store.save(false);
        self.store.refresh_delete_arm();
        self.draw_list(p, RectF { w: LIST_W, ..area }, hits);
        self.draw_note(p, RectF { x: area.x + LIST_W + GAP, w: area.w - LIST_W - GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Note(a) = a else { return false };
        self.written();
        match a {
            NoteAction::New => {
                self.new_note();
                self.text.keys.focus(ctx.hwnd);
            }
            NoteAction::Open(i) => self.open_note(*i),
            NoteAction::Pin => self.store.toggle_pin_open(),
            NoteAction::CopyPinned => {
                if let Some((_, full)) = super::pinned_info(&self.store.notes) {
                    let _ = crate::clipboard::watch::write(ctx.hwnd, crate::clipboard::watch::Payload::Text(full));
                    self.copied_until = tick_ms() + 1800;
                }
            }
            NoteAction::UnpinPinned => self.store.unpin_all(),
            NoteAction::Delete => self.delete(),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if matches!(e, AppEvent::ConfigChanged) && self.store.file.is_none() {
            self.load(data_dir().join("notes.json"));
            return true;
        }
        false
    }

    fn pinned_note(&self) -> Option<(String, bool)> {
        super::pinned_info(&self.store.notes).map(|(title, _)| (title.to_string(), tick_ms() < self.copied_until))
    }

    fn tick_ms(&self) -> Option<u32> {
        (self.store.dirty || self.store.delete_armed.is_some()).then_some(500)
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if !self.text.keys.active() {
            return false;
        }
        if c == '\u{1b}' {
            self.text.keys.release();
            return true;
        }
        self.text.on_char(c, ctx.hwnd);
        self.written();
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        let meant = self.text.keys.active() && self.text.on_key(key);
        self.written();
        meant
    }

    fn on_press(&mut self, x: f32, y: f32, ctx: &mut Ctx) -> bool {
        if !self.text.press(x, y) {
            return false;
        }
        self.text.keys.focus(ctx.hwnd);
        true
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        self.text.drag(x, y);
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.over_list = self.list.contains(x, y);
    }

    fn holds_open(&self) -> bool {
        self.text.keys.has_keyboard()
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        if self.over_list {
            self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        } else {
            self.text.on_wheel(delta);
        }
        true
    }
}

impl Drop for NotesPanel {
    fn drop(&mut self) {
        self.written();
        self.store.save(true);
    }
}
