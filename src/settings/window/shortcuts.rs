//! Interactive Settings block card for searching, creating, recording,
//! toggling, and deleting custom global keyboard shortcuts.

use windows::Win32::Foundation::WPARAM;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_ESCAPE, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT,
};

use super::super::widgets::{self, INSET, Pointer, R_CONTROL, WHITE, faint};
use super::{Hit, Win};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::window::custom_hotkeys::{self, ShortcutAction};

const ROW_H: f32 = 34.0;
const ROW_GAP: f32 = 6.0;

pub(super) fn shortcuts_height() -> f32 {
    let items = custom_hotkeys::load();
    150.0 + items.len().max(1) as f32 * (ROW_H + ROW_GAP)
}

pub(super) fn matching_actions(query: &str) -> Vec<ShortcutAction> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return ShortcutAction::ALL.to_vec();
    }
    ShortcutAction::ALL
        .iter()
        .copied()
        .filter(|a| tr(a.label()).to_ascii_lowercase().contains(&q))
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_shortcuts(
    p: &mut Painter,
    ptr: &Pointer,
    r: RectF,
    recording_id: Option<u32>,
    draft_action: ShortcutAction,
    err: Option<&str>,
    query: &str,
    search_focused: bool,
    hits: &mut Vec<(RectF, Hit)>,
) {
    let all_items = custom_hotkeys::load();
    let w = r.w - 2.0 * INSET;
    let x0 = r.x + INSET;
    let mut y = r.y + 54.0;

    // 1. Search bar for actions & saved shortcuts
    let s_bar = RectF { x: x0, y, w, h: 30.0 };
    p.round_rect(s_bar, R_CONTROL, faint(if search_focused { 0x1E } else { 0x12 }));
    p.round_rect_stroke(s_bar, R_CONTROL, 1.0, if search_focused { p.theme.accent } else { faint(0x24) });
    p.icon('\u{E721}', RectF { x: s_bar.x + 8.0, y: s_bar.y, w: 20.0, h: s_bar.h }, 12.0, faint(0xAA));
    let s_lbl = if query.is_empty() { tr("Search actions (e.g. pause, notes)…") } else { query };
    let s_col = if query.is_empty() { faint(0x80) } else { WHITE };
    p.text(s_lbl, RectF { x: s_bar.x + 32.0, y: s_bar.y, w: s_bar.w - 64.0, h: s_bar.h }, &TextStyle { size: 12.0, color: s_col, ..TextStyle::default() });
    hits.push((s_bar, Hit::ShortcutSearchFocus));
    if !query.is_empty() {
        let clr = RectF { x: s_bar.x + s_bar.w - 28.0, y: s_bar.y + 3.0, w: 24.0, h: 24.0 };
        p.icon('\u{E711}', clr, 9.5, faint(0xBB));
        hits.push((clr, Hit::ShortcutSearchClear));
    }
    y += 38.0;

    // 2. Builder bar: [< Action >] + [+ Add Shortcut]
    let matches = matching_actions(query);
    let shown_action = if matches.contains(&draft_action) { draft_action } else { matches.first().copied().unwrap_or(draft_action) };
    let add_w = 132.0;
    let act_w = (w - add_w - 10.0).max(180.0);
    let bar = RectF { x: x0, y, w: act_w, h: 32.0 };
    p.round_rect(bar, R_CONTROL, faint(0x16));
    p.round_rect_stroke(bar, R_CONTROL, 1.0, faint(0x28));

    let prev_r = RectF { x: bar.x + 2.0, y: bar.y + 2.0, w: 28.0, h: 28.0 };
    p.icon('\u{E76B}', prev_r, 10.0, faint(if matches.len() > 1 { 0xDD } else { 0x55 }));
    if matches.len() > 1 { hits.push((prev_r, Hit::ShortcutDraftStep(-1))); }

    let next_r = RectF { x: bar.x + bar.w - 30.0, y: bar.y + 2.0, w: 28.0, h: 28.0 };
    p.icon('\u{E76C}', next_r, 10.0, faint(if matches.len() > 1 { 0xDD } else { 0x55 }));
    if matches.len() > 1 { hits.push((next_r, Hit::ShortcutDraftStep(1))); }

    let lbl_txt = if matches.is_empty() {
        tr("No matching action").to_string()
    } else if !query.trim().is_empty() {
        let pos = matches.iter().position(|a| *a == shown_action).unwrap_or(0) + 1;
        format!("{} ({}/{})", tr(shown_action.label()), pos, matches.len())
    } else {
        tr(shown_action.label()).to_string()
    };
    p.text(
        &lbl_txt,
        RectF { x: bar.x + 32.0, y: bar.y, w: bar.w - 64.0, h: bar.h },
        &TextStyle { size: 12.5, weight: 600, color: if matches.is_empty() { faint(0x70) } else { WHITE }, align: Align::Center, ..TextStyle::default() },
    );

    let add_r = RectF { x: x0 + act_w + 10.0, y, w: add_w, h: 32.0 };
    let can_add = !matches.is_empty();
    let add_bg = if !can_add { faint(0x10) } else if ptr.look(add_r) != widgets::Look::Idle { p.theme.accent } else { faint(0x24) };
    let add_fg = if !can_add { faint(0x55) } else if ptr.look(add_r) != widgets::Look::Idle { crate::config::theme::INK } else { WHITE };
    p.round_rect(add_r, R_CONTROL, add_bg);
    p.text(tr("+ Add Shortcut"), add_r, &TextStyle { size: 12.0, weight: 600, color: add_fg, align: Align::Center, ..TextStyle::default() });
    if can_add { hits.push((add_r, Hit::ShortcutAdd)); }
    y += 40.0;

    if let Some(msg) = err {
        p.text(msg, RectF { x: x0, y: y - 4.0, w, h: 16.0 }, &TextStyle { size: 11.0, color: Rgba(0xFF, 0x70, 0x70, 0xFF), ..TextStyle::default() });
    }

    let q = query.trim().to_ascii_lowercase();
    let items: Vec<_> = all_items
        .into_iter()
        .filter(|it| q.is_empty() || tr(it.action.label()).to_ascii_lowercase().contains(&q) || it.keys.to_ascii_lowercase().contains(&q))
        .collect();
    if items.is_empty() {
        let hint = if q.is_empty() { tr("No custom shortcuts yet. Pick an action above and click + Add Shortcut.") } else { tr("No saved shortcuts match your search.") };
        p.text(hint, RectF { x: x0, y: y + 8.0, w, h: 20.0 }, &TextStyle { size: 12.0, color: faint(0x88), ..TextStyle::default() });
        return;
    }

    for item in items {
        let row = RectF { x: x0, y, w, h: ROW_H };
        p.round_rect(row, R_CONTROL, faint(if item.enabled { 0x16 } else { 0x0C }));

        let act_r = RectF { x: row.x + 10.0, y: row.y, w: (row.w - 252.0).max(110.0), h: row.h };
        p.text(tr(item.action.label()), act_r, &TextStyle { size: 12.5, weight: 600, color: if item.enabled { WHITE } else { faint(0x88) }, ..TextStyle::default() });
        hits.push((act_r, Hit::ShortcutCycle(item.id)));

        let rec = recording_id == Some(item.id);
        let key_r = RectF { x: row.x + row.w - 236.0, y: row.y + 5.0, w: 138.0, h: 24.0 };
        p.round_rect(key_r, 8.0, if rec { p.theme.accent } else { faint(0x22) });
        if rec { p.round_rect_stroke(key_r, 8.0, 1.2, WHITE); }
        let key_txt = if rec { tr("Press keys…") } else if item.keys.is_empty() { tr("Click to bind") } else { item.keys.as_str() };
        p.text(key_txt, key_r, &TextStyle { size: 11.5, weight: 600, color: if rec { crate::config::theme::INK } else { WHITE }, align: Align::Center, mono: true, ..TextStyle::default() });
        hits.push((key_r, Hit::ShortcutRecord(item.id)));

        let tog_r = RectF { x: row.x + row.w - 90.0, y: row.y + 5.0, w: 52.0, h: 24.0 };
        p.round_rect(tog_r, 12.0, if item.enabled { p.theme.accent } else { faint(0x18) });
        p.text(tr(if item.enabled { "On" } else { "Off" }), tog_r, &TextStyle { size: 11.0, weight: 600, color: if item.enabled { crate::config::theme::INK } else { WHITE }, align: Align::Center, ..TextStyle::default() });
        hits.push((tog_r, Hit::ShortcutToggle(item.id)));

        let del_r = RectF { x: row.x + row.w - 32.0, y: row.y + 5.0, w: 26.0, h: 24.0 };
        p.round_rect(del_r, 6.0, faint(0x18));
        p.icon('\u{E711}', del_r, 9.5, faint(0xCC));
        hits.push((del_r, Hit::ShortcutDelete(item.id)));

        y += ROW_H + ROW_GAP;
    }
}

impl Win {
    pub(super) fn sync_shortcut_draft(&mut self) {
        let matches = matching_actions(&self.view.shortcut_query);
        if let Some(&first) = matches.first() && !matches.contains(&self.view.draft_action) {
            self.view.draft_action = first;
        }
    }

    pub(super) fn handle_shortcut_hit(&mut self, hit: Hit) -> bool {
        match hit {
            Hit::ShortcutSearchFocus => {
                self.view.shortcut_search_focused = true;
                self.view.search_focused = false;
                self.view.recording_shortcut = None;
            }
            Hit::ShortcutSearchClear => {
                self.view.shortcut_query.clear();
                self.view.shortcut_search_focused = true;
                self.sync_shortcut_draft();
            }
            Hit::ShortcutDraftStep(delta) => {
                let matches = matching_actions(&self.view.shortcut_query);
                if !matches.is_empty() {
                    let cur = matches.iter().position(|a| *a == self.view.draft_action).unwrap_or(0);
                    let next = if delta < 0 { (cur + matches.len() - 1) % matches.len() } else { (cur + 1) % matches.len() };
                    self.view.draft_action = matches[next];
                }
                self.view.shortcut_err = None;
            }
            Hit::ShortcutAdd => {
                self.sync_shortcut_draft();
                let mut list = custom_hotkeys::load();
                let id = custom_hotkeys::add_shortcut(&mut list, self.view.draft_action, String::new());
                custom_hotkeys::save(&list);
                self.view.shortcut_search_focused = false;
                self.view.recording_shortcut = Some(id);
                self.view.shortcut_err = None;
            }
            Hit::ShortcutRecord(id) => {
                self.view.shortcut_search_focused = false;
                self.view.recording_shortcut = if self.view.recording_shortcut == Some(id) { None } else { Some(id) };
                self.view.shortcut_err = None;
            }
            Hit::ShortcutCycle(id) => {
                let mut list = custom_hotkeys::load();
                if let Some(item) = list.iter_mut().find(|s| s.id == id) {
                    item.action = item.action.next();
                    custom_hotkeys::save(&list);
                }
            }
            Hit::ShortcutToggle(id) => {
                let mut list = custom_hotkeys::load();
                if let Some(item) = list.iter_mut().find(|s| s.id == id) {
                    item.enabled = !item.enabled;
                    custom_hotkeys::save(&list);
                }
            }
            Hit::ShortcutDelete(id) => {
                let mut list = custom_hotkeys::load();
                list.retain(|s| s.id != id);
                custom_hotkeys::save(&list);
                if self.view.recording_shortcut == Some(id) {
                    self.view.recording_shortcut = None;
                }
            }
            _ => return false,
        }
        self.redraw();
        true
    }

    pub(super) fn on_shortcut_key(&mut self, wparam: WPARAM) {
        let Some(id) = self.view.recording_shortcut else { return };
        let vk = (wparam.0 & 0xFFFF) as u16;
        if matches!(vk, k if k == VK_CONTROL.0 || k == VK_MENU.0 || k == VK_SHIFT.0 || k == VK_LWIN.0 || k == VK_RWIN.0 || k == 0xA0 || k == 0xA1 || k == 0xA2 || k == 0xA3 || k == 0xA4 || k == 0xA5) {
            return;
        }
        if vk == VK_ESCAPE.0 {
            self.view.recording_shortcut = None;
            self.view.shortcut_err = None;
            self.redraw();
            return;
        }
        let down = |k: i32| unsafe { GetKeyState(k) < 0 };
        let mut mods = 0u32;
        if down(i32::from(VK_CONTROL.0)) { mods |= MOD_CONTROL.0; }
        if down(i32::from(VK_MENU.0)) { mods |= MOD_ALT.0; }
        if down(i32::from(VK_SHIFT.0)) { mods |= MOD_SHIFT.0; }
        if down(i32::from(VK_LWIN.0)) || down(i32::from(VK_RWIN.0)) { mods |= MOD_WIN.0; }
        let Some(hk) = crate::window::hotkeys::Hotkey::from_vk(mods, vk) else {
            self.view.shortcut_err = Some(tr("Include Ctrl, Alt, or Win with a key (e.g. Ctrl+Alt+N).").into());
            self.redraw();
            return;
        };
        let mut list = custom_hotkeys::load();
        if let Some(item) = list.iter_mut().find(|s| s.id == id) {
            item.keys = hk.to_string();
            item.enabled = true;
            custom_hotkeys::save(&list);
        }
        self.view.recording_shortcut = None;
        self.view.shortcut_err = None;
        self.redraw();
    }

    pub(super) fn on_char(&mut self, wparam: WPARAM) {
        let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
        if self.view.shortcut_search_focused {
            match ch {
                '\u{08}' => { self.view.shortcut_query.pop(); }
                '\u{1B}' => { self.view.shortcut_query.clear(); self.view.shortcut_search_focused = false; }
                c if !c.is_control() && self.view.shortcut_query.chars().count() < 32 => {
                    self.view.shortcut_query.push(c);
                }
                _ => {}
            }
            self.sync_shortcut_draft();
        } else {
            match ch {
                '\u{08}' => { self.view.search.pop(); self.view.scroll = 0.0; }
                '\u{1B}' => { self.view.search.clear(); self.view.search_focused = false; self.view.scroll = 0.0; }
                c if !c.is_control() && self.view.search.chars().count() < 40 => { self.view.search.push(c); self.view.scroll = 0.0; }
                _ => {}
            }
        }
        self.redraw();
    }
}
