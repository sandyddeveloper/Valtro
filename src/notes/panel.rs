//! Advanced Notes tab: searchable folder sidebar, Desktop Folder Modal launcher,
//! color/tag/checklist actions, soft Trash restore, and Closed Pill scratchpad sync.

use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::desktop_modal;
use super::sidebar::{LIST_W, draw_sidebar, faint};
use super::store::{NoteFilter, NotesStore};
use crate::clipboard::panel::{clear_confirmed, now_unix_ms, relative_time, tick_ms};
use crate::config::{Rgba, data_dir};
use crate::controls::system;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::ui::textbox::TextBox;

const GAP: f32 = 10.0;
const RADIUS: f32 = 14.0;
const PAD: f32 = 12.0;
const BAR_H: f32 = 24.0;
const FOOT_H: f32 = 22.0;
const TEXT: f32 = 13.5;
const WHEEL_STEP: f32 = 33.0;
const DANGER: Rgba = Rgba(0xFF, 0x6B, 0x62, 0xFF);
const MINT: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);

#[derive(Clone, Debug, PartialEq)]
pub enum NoteAction {
    New,
    Open(usize),
    OpenDesktop,
    FocusSearch,
    SetFilter(NoteFilter),
    CycleColor,
    CycleFolder,
    InsertCheckbox,
    CopyOpen,
    ExportMd,
    OpenUrl(String),
    Restore,
    Pin,
    CopyPinned,
    UnpinPinned,
    Delete,
}

#[derive(Default)]
pub struct NotesPanel {
    pub(super) store: NotesStore,
    pub(super) text: TextBox,
    search: Field,
    scroll: f32,
    copied_until: u64,
    exported_until: u64,
    list: RectF,
    over_list: bool,
}

impl NotesPanel {
    pub fn new() -> Self { Self::default() }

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

    fn draw_editor_header(&self, p: &mut Painter, bar: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let cur = self.store.notes.get(self.store.open);
        let acc = cur.map_or(theme.accent, |n| n.color.accent(theme.accent));
        let folder = cur.map_or("General", |n| n.folder_name());

        // Color dot + Folder chip.
        let c_r = RectF { w: 22.0, ..bar };
        p.circle(c_r.x + 11.0, c_r.y + c_r.h * 0.5, 5.5, acc);
        hits.push(HitRegion { rect: c_r, action: Action::Note(NoteAction::CycleColor), drag: false });

        let f_lbl = tr(folder);
        let fst = TextStyle { size: 10.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let fw = (p.text_width(f_lbl, &fst).ceil() + 14.0).clamp(48.0, 96.0);
        let f_r = RectF { x: c_r.x + 24.0, w: fw, ..bar };
        p.round_rect(f_r, f_r.h / 2.0, faint(acc, 0x26));
        p.text(f_lbl, f_r, &fst);
        hits.push(HitRegion { rect: f_r, action: Action::Note(NoteAction::CycleFolder), drag: false });

        // Right tool buttons: Insert Checkbox, Copy, Export .md, optional URL quick-open.
        let mut rx = bar.x + bar.w;
        let btn = |x: f32| RectF { x, w: 24.0, ..bar };
        let exp_r = btn(rx - 24.0);
        p.icon('\u{E78C}', exp_r, 11.0, if tick_ms() < self.exported_until { MINT } else { theme.subtext });
        hits.push(HitRegion { rect: exp_r, action: Action::Note(NoteAction::ExportMd), drag: false });
        rx -= 26.0;

        let cpy_r = btn(rx - 24.0);
        p.icon('\u{E8C8}', cpy_r, 11.0, if tick_ms() < self.copied_until { MINT } else { theme.subtext });
        hits.push(HitRegion { rect: cpy_r, action: Action::Note(NoteAction::CopyOpen), drag: false });
        rx -= 26.0;

        let chk_r = btn(rx - 24.0);
        p.icon('\u{E73A}', chk_r, 11.0, theme.subtext);
        hits.push(HitRegion { rect: chk_r, action: Action::Note(NoteAction::InsertCheckbox), drag: false });
        rx -= 26.0;

        if let Some(url) = cur.and_then(|n| n.first_url()) {
            let link_r = btn(rx - 24.0);
            p.icon('\u{E71B}', link_r, 11.0, theme.accent);
            hits.push(HitRegion { rect: link_r, action: Action::Note(NoteAction::OpenUrl(url.to_string())), drag: false });
        }
    }

    fn draw_note(&mut self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.round_rect(r, RADIUS, faint(theme.text, if self.text.keys.active() { 0x1C } else { 0x12 }));
        let head = RectF { x: r.x + PAD, y: r.y + 8.0, w: r.w - 2.0 * PAD, h: BAR_H };
        self.draw_editor_header(p, head, hits);

        let foot = RectF { x: r.x + PAD, y: r.y + r.h - FOOT_H - 6.0, w: r.w - 2.0 * PAD, h: FOOT_H };
        let area = RectF { x: r.x + PAD, y: head.y + BAR_H + 6.0, w: r.w - 2.0 * PAD, h: foot.y - (head.y + BAR_H + 8.0) };
        self.text.draw(p, area, tr("Write something down…"), TEXT);

        let Some(n) = self.store.open_note() else { return };
        let small = TextStyle { size: 10.5, color: theme.subtext, ..TextStyle::default() };
        let now = now_unix_ms();
        let saved = if self.store.dirty { "…".into() }
            else if now - n.at_ms < 60_000 { tr("Saved just now").into() }
            else { trf("Saved {} ago", &[&relative_time(now, n.at_ms)]) };
        let stats = format!("{saved} · {}w", n.word_count());
        p.text(&stats, RectF { w: foot.w - 134.0, ..foot }, &small);

        if n.is_trashed() {
            let rst = RectF { x: foot.x + foot.w - 110.0, w: 68.0, ..foot };
            p.round_rect(rst, rst.h / 2.0, faint(MINT, 0x2E));
            p.text(tr("Restore"), rst, &TextStyle { weight: 600, color: MINT, align: Align::Center, ..small });
            hits.push(HitRegion { rect: rst, action: Action::Note(NoteAction::Restore), drag: false });
        } else {
            let pin_r = RectF { x: foot.x + foot.w - 48.0, w: 24.0, ..foot };
            p.icon('\u{E718}', pin_r, 11.5, if n.pinned { theme.accent } else { theme.subtext });
            hits.push(HitRegion { rect: pin_r, action: Action::Note(NoteAction::Pin), drag: false });
        }

        let bin = if clear_confirmed(self.store.delete_armed, tick_ms()) {
            let b = RectF { x: foot.x + foot.w - 100.0, w: 100.0, ..foot };
            p.round_rect(b, b.h / 2.0, faint(DANGER, 0x33));
            p.text(if n.is_trashed() { tr("Erase?") } else { tr("Trash it?") }, b, &TextStyle { weight: 600, color: DANGER, align: Align::Center, ..small });
            b
        } else {
            let b = RectF { x: foot.x + foot.w - 20.0, w: 24.0, ..foot };
            p.icon('\u{E74D}', b, 12.0, theme.subtext);
            b
        };
        hits.push(HitRegion { rect: bin, action: Action::Note(NoteAction::Delete), drag: false });
    }
}

impl Panel for NotesPanel {
    fn id(&self) -> PanelId { PanelId::Notes }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.load(data_dir().join("notes.json"));
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.text.keys.release();
        self.search.release();
        self.written();
        self.store.save(true);
        let text = self.store.tidy_preserving_open();
        self.text.set(&text);
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.store.save(false);
        self.store.refresh_delete_arm();
        draw_sidebar(p, RectF { w: LIST_W, ..area }, &self.store, &self.search, &mut self.scroll, &mut self.list, hits);
        self.draw_note(p, RectF { x: area.x + LIST_W + GAP, w: area.w - LIST_W - GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Note(a) = a else { return false };
        self.written();
        match a {
            NoteAction::New => { self.search.release(); self.new_note(); self.text.keys.focus(ctx.hwnd); }
            NoteAction::Open(i) => { self.search.release(); self.open_note(*i); }
            NoteAction::OpenDesktop => { self.store.save(true); desktop_modal::open(); }
            NoteAction::FocusSearch => { self.text.keys.release(); self.search.focus(ctx.hwnd); }
            NoteAction::SetFilter(f) => { self.store.filter = f.clone(); if let Some(t) = self.store.select_first_matching() { self.text.set(&t); } self.scroll = 0.0; }
            NoteAction::CycleColor => self.store.cycle_open_color(),
            NoteAction::CycleFolder => self.store.cycle_open_folder(),
            NoteAction::InsertCheckbox => {
                for ch in "\n- [ ] ".chars() { self.text.on_char(ch, ctx.hwnd); }
                self.written();
                self.text.keys.focus(ctx.hwnd);
            }
            NoteAction::CopyOpen => if let Some(n) = self.store.open_note() { let _ = crate::clipboard::watch::write(ctx.hwnd, crate::clipboard::watch::Payload::Text(&n.text)); self.copied_until = tick_ms() + 1800; }
            NoteAction::ExportMd => if self.store.export_open_md().is_some() { self.exported_until = tick_ms() + 1800; }
            NoteAction::OpenUrl(url) => system::open(url),
            NoteAction::Restore => if let Some(t) = self.store.restore_open() { self.text.set(&t); }
            NoteAction::Pin => self.store.toggle_pin_open(),
            NoteAction::CopyPinned => if let Some((_, full)) = super::pinned_info(&self.store.notes) { let _ = crate::clipboard::watch::write(ctx.hwnd, crate::clipboard::watch::Payload::Text(full)); self.copied_until = tick_ms() + 1800; }
            NoteAction::UnpinPinned => self.store.unpin_all(),
            NoteAction::Delete => self.delete(),
        }
        ctx.tx.send(AppEvent::NotesChanged);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if matches!(e, AppEvent::ConfigChanged | AppEvent::NotesChanged) {
            let cur_id = self.store.open_note().map(|n| n.id);
            self.load(data_dir().join("notes.json"));
            if let Some(id) = cur_id && let Some(txt) = self.store.select_by_id(id) { self.text.set(&txt); }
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
        if self.search.active() {
            match c {
                '\u{1b}' => { self.search.text.clear(); self.search.release(); }
                c => self.search.type_char(c),
            }
            return true;
        }
        if !self.text.keys.active() { return false; }
        if c == '\u{1b}' { self.text.keys.release(); return true; }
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
        if !self.text.press(x, y) { return false; }
        self.search.release();
        self.text.keys.focus(ctx.hwnd);
        true
    }

    fn on_press_move(&mut self, x: f32, y: f32) { self.text.drag(x, y); }
    fn on_hover(&mut self, x: f32, y: f32) { self.over_list = self.list.contains(x, y); }
    fn holds_open(&self) -> bool { self.text.keys.has_keyboard() || self.search.has_keyboard() }
    fn smooth_wheel(&self) -> bool { true }
    fn set_scroll(&mut self, v: f32) { self.scroll = v; }
    fn on_wheel(&mut self, delta: i32) -> bool {
        if self.over_list { self.scroll -= delta as f32 / 120.0 * WHEEL_STEP; } else { self.text.on_wheel(delta); }
        true
    }
}

impl Drop for NotesPanel {
    fn drop(&mut self) {
        self.written();
        self.store.save(true);
    }
}
