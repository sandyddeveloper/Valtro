//! Advanced Todo tab: quick compose with Paper Pin, filters, subtasks, reminders, and Sticky Paper sync.

use super::remind::{self as todo_remind, quick_due};
use super::sticky;
use super::store::{TodoFilter, TodoStore};
use super::views::{ROW_GAP, ROW_H, draw_compose, draw_drawer, draw_filters, draw_task_row, faint, row_height};
use crate::calendar::remind;
use crate::config::data_dir;
use crate::events::AppEvent;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::field::Field;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const WRITE_H: f32 = 32.0;
const FILTER_H: f32 = 24.0;
const GAP: f32 = 6.0;
const BOX_W: f32 = 28.0;
const WHEEL_STEP: f32 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub enum TodoAction {
    Write,
    TogglePinNew,
    ToggleSearch,
    FocusSearch,
    SetFilter(TodoFilter),
    ToggleId(u64),
    RemoveId(u64),
    Expand(u64),
    CyclePriority(u64),
    CycleRepeat(u64),
    QuickDue(u64, u8),
    PinPaper(u64),
    StartRename(u64),
    WriteSubtask(u64),
    ToggleSub(u64, usize),
    ShowDone,
    ClearDone,
    CloseSticky,
}

pub struct TodoPanel {
    pub(super) store: TodoStore,
    field: Field,
    search_field: Field,
    sub_field: Field,
    rename_field: Field,
    searching: bool,
    pin_new: bool,
    scroll: f32,
    list: RectF,
    over_list: bool,
}

impl Default for TodoPanel {
    fn default() -> Self {
        Self {
            store: TodoStore::default(),
            field: Field::default(),
            search_field: Field::default(),
            sub_field: Field::default(),
            rename_field: Field::default(),
            searching: false,
            pin_new: true,
            scroll: 0.0,
            list: RectF::default(),
            over_list: false,
        }
    }
}

impl TodoPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn reload(&mut self) {
        self.store.load(data_dir().join("todos.json"));
    }

    fn draw_done_line(&self, p: &mut Painter, row: RectF, seen: RectF, done: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        p.icon(if self.store.show_done { '\u{E70D}' } else { '\u{E76C}' }, RectF { w: BOX_W, ..row }, 10.0, theme.subtext);
        let st = TextStyle { size: 12.0, weight: 600, color: theme.subtext, ..TextStyle::default() };
        p.text(&trf("{} done", &[&done]), RectF { x: row.x + BOX_W + 4.0, w: row.w - BOX_W - 90.0, ..row }, &st);
        let fold = RectF { y: seen.y, h: seen.h, w: row.w - 80.0, ..row };
        hits.push(HitRegion { rect: fold, action: Action::Todo(TodoAction::ShowDone), drag: false });
        if self.store.show_done {
            let b = RectF { x: row.x + row.w - 70.0, y: row.y + 3.0, w: 66.0, h: row.h - 6.0 };
            p.round_rect(b, b.h / 2.0, faint(theme.text, 0x1C));
            p.text(tr("Clear"), b, &TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: RectF { y: seen.y.max(b.y), h: b.h.min(seen.h), ..b }, action: Action::Todo(TodoAction::ClearDone), drag: false });
        }
    }

    fn draw_list(&mut self, p: &mut Painter, list: RectF, now: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        self.list = list;
        let query = if self.searching { self.search_field.text.as_str() } else { "" };
        let visible = self.store.visible_indices(now, query);
        if visible.is_empty() {
            let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Nothing to do"), RectF { h: ROW_H, ..list }, &st);
            return;
        }
        let open_idx: Vec<usize> = visible.iter().copied().filter(|&i| !self.store.items[i].done).collect();
        let done_idx: Vec<usize> = visible.iter().copied().filter(|&i| self.store.items[i].done).collect();
        let mut rows: Vec<(Option<usize>, f32)> = open_idx.iter().map(|&i| {
            let exp = self.store.expanded_id == Some(self.store.items[i].id);
            (Some(i), row_height(&self.store.items[i], exp))
        }).collect();
        if !done_idx.is_empty() {
            rows.push((None, ROW_H));
            if self.store.show_done {
                for &i in &done_idx { rows.push((Some(i), ROW_H)); }
            }
        }
        let all: f32 = rows.iter().map(|(_, h)| *h + ROW_GAP).sum::<f32>() - ROW_GAP;
        self.scroll = self.scroll.min(all - list.h).max(0.0);
        crate::ui::scroll::report(list, self.scroll, all, false, WHEEL_STEP);
        p.push_clip(list);
        let mut y = list.y - self.scroll;
        for (what, h) in rows {
            let row = RectF { y, h, ..list };
            y += h + ROW_GAP;
            if row.y + row.h <= list.y || row.y >= list.y + list.h { continue; }
            let top = row.y.max(list.y);
            let seen = RectF { y: top, h: (row.y + row.h).min(list.y + list.h) - top, ..row };
            match what {
                Some(i) => {
                    let t = &self.store.items[i];
                    let exp = self.store.expanded_id == Some(t.id);
                    let rf = (self.store.renaming_id == Some(t.id)).then_some(&self.rename_field);
                    draw_task_row(p, row, seen, t, now, exp, rf, hits);
                    if exp { draw_drawer(p, row, seen, t, &self.sub_field, hits); }
                }
                None => self.draw_done_line(p, row, seen, done_idx.len(), hits),
            }
        }
        p.pop_clip();
    }

    fn complete_with_celebration(&mut self, id: u64, ctx: &mut Ctx) {
        let was_pinned = self.store.idx_by_id(id).map(|i| (!self.store.items[i].done, self.store.items[i].pinned_paper, self.store.items[i].text.clone()));
        if let Some((true, true, title)) = was_pinned && self.store.toggle_by_id(id, remind::now()) == Some(true) {
            sticky::celebrate_completion(title);
            ctx.tx.send(AppEvent::TodoChanged);
            return;
        }
        let _ = self.store.toggle_by_id(id, remind::now());
        ctx.tx.send(AppEvent::TodoChanged);
    }
}

impl Panel for TodoPanel {
    fn id(&self) -> PanelId { PanelId::Todo }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.reload();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.field.release();
        self.search_field.release();
        self.sub_field.release();
        self.rename_field.release();
        self.store.renaming_id = None;
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let now = remind::now();
        draw_compose(p, RectF { h: WRITE_H, ..area }, now, &self.field, self.pin_new, hits);
        let filt_r = RectF { y: area.y + WRITE_H + GAP, h: FILTER_H, ..area };
        draw_filters(p, filt_r, &self.store, now, self.searching, &self.search_field, hits);
        let list = RectF { y: filt_r.y + FILTER_H + GAP, h: area.h - WRITE_H - FILTER_H - GAP * 2.0, ..area };
        self.draw_list(p, list, now, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Todo(a) = a else { return false };
        let now = remind::now();
        match a {
            TodoAction::Write => { (self.search_field.release(), self.sub_field.release(), self.rename_field.release()); self.field.focus(ctx.hwnd); }
            TodoAction::TogglePinNew => self.pin_new = !self.pin_new,
            TodoAction::ToggleSearch => {
                self.searching = !self.searching;
                if self.searching { self.search_field.focus(ctx.hwnd); } else { self.search_field.text.clear(); self.search_field.release(); }
            }
            TodoAction::FocusSearch => self.search_field.focus(ctx.hwnd),
            TodoAction::SetFilter(f) => { self.store.filter = f.clone(); self.scroll = 0.0; }
            TodoAction::ToggleId(id) => self.complete_with_celebration(*id, ctx),
            TodoAction::RemoveId(id) => { self.store.remove_by_id(*id); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::Expand(id) => self.store.expanded_id = (self.store.expanded_id != Some(*id)).then_some(*id),
            TodoAction::CyclePriority(id) => { self.store.cycle_priority(*id); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::CycleRepeat(id) => { self.store.cycle_repeat(*id, now); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::QuickDue(id, p) => { self.store.set_due(*id, Some(quick_due(*p, now))); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::PinPaper(id) => { self.store.toggle_pin_paper(*id); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::StartRename(id) => {
                self.store.renaming_id = Some(*id);
                if let Some(i) = self.store.idx_by_id(*id) { self.rename_field.text = self.store.items[i].text.clone(); }
                self.rename_field.focus(ctx.hwnd);
            }
            TodoAction::WriteSubtask(id) => { self.store.expanded_id = Some(*id); self.sub_field.focus(ctx.hwnd); }
            TodoAction::ToggleSub(id, s) => { self.store.toggle_subtask(*id, *s); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::ShowDone => self.store.show_done = !self.store.show_done,
            TodoAction::ClearDone => { self.store.clear_done(); ctx.tx.send(AppEvent::TodoChanged); }
            TodoAction::CloseSticky => sticky::close_to_pill(),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        if matches!(e, AppEvent::TodoChanged | AppEvent::TodoReminderDue) {
            let _ = todo_remind::any_pinned_paper();
            self.reload();
            return true;
        }
        false
    }

    fn on_char(&mut self, c: char, ctx: &mut Ctx) -> bool {
        if self.rename_field.active() {
            match c {
                '\r' => { if let Some(id) = self.store.renaming_id.take() { self.store.rename(id, &self.rename_field.text); ctx.tx.send(AppEvent::TodoChanged); } self.rename_field.release(); }
                '\u{1b}' => { self.store.renaming_id = None; self.rename_field.release(); }
                c => self.rename_field.type_char(c),
            }
            return true;
        }
        if self.sub_field.active() {
            match c {
                '\r' => { if let Some(id) = self.store.expanded_id { self.store.add_subtask(id, &self.sub_field.text); self.sub_field.text.clear(); ctx.tx.send(AppEvent::TodoChanged); } }
                '\u{1b}' => self.sub_field.release(),
                c => self.sub_field.type_char(c),
            }
            return true;
        }
        if self.search_field.active() {
            match c {
                '\u{1b}' => { self.search_field.text.clear(); self.search_field.release(); self.searching = false; }
                c => self.search_field.type_char(c),
            }
            return true;
        }
        if !self.field.active() { return false; }
        match c {
            '\r' => {
                let text = self.field.text.clone();
                if self.store.add_rich(&text, remind::now(), self.pin_new).is_some() {
                    self.field.text.clear();
                    ctx.tx.send(AppEvent::TodoChanged);
                }
            }
            '\u{1b}' if self.field.text.is_empty() => self.field.release(),
            c => self.field.type_char(c),
        }
        true
    }

    fn on_hover(&mut self, x: f32, y: f32) { self.over_list = self.list.contains(x, y); }
    fn holds_open(&self) -> bool { self.field.has_keyboard() || self.search_field.has_keyboard() || self.sub_field.has_keyboard() || self.rename_field.has_keyboard() }
    fn smooth_wheel(&self) -> bool { true }
    fn set_scroll(&mut self, v: f32) { self.scroll = v; }
    fn on_wheel(&mut self, delta: i32) -> bool {
        if !self.over_list { return false; }
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }
}
