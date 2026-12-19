//! The app buttons: what a click does, the glass menus (right click on an
//! app or the dock, and "more"), the windows flyout, and where a minimised
//! window animates to.

mod flyout_win;
mod icons_resolve;
mod menu;
mod menu_exec;
mod menu_lines;
#[cfg(test)]
mod tests;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::SystemInformation::GetTickCount64;

use super::bar::{ICON, TaskCell};
use super::flyout::{self, Flyout, FlyoutKind, MenuRowKind, RowHit};
use super::jumplist::JumpAction;
use super::pins::{self, PinTarget};
use super::tasks::{self, Group, TaskClick, click_action};
use super::tray::host::Icon;
use super::{Host, badges, icons, winwatch};
use crate::config::BarApps;
use crate::i18n::trf;
use crate::layout::{RectF, RectI};
use crate::settings::edit::{save_key, toml_array};
use crate::window::tray::TrayCommand;
use crate::{log};

/// The least size of the icon drawn grown under the pointer (px).
pub(super) const LARGE_PX: i32 = 48;
/// The windows flyout lists at most this many.
pub(super) const MAX_ROWS: usize = 12;
/// Segoe Fluent Icons' close glyph.
pub(super) const GLYPH_CLOSE: char = '\u{E8BB}';
/// "End task": a stop sign.
pub(super) const GLYPH_END: char = '\u{E71A}';
pub(super) const CLOSE_SIZE: f32 = 10.0;
pub(super) const ROW_TEXT: f32 = 13.0;
pub(super) const HEADER_TEXT: f32 = 11.5;
pub(super) const SEP_ALPHA: u8 = 0x22;
pub(super) const ROW_INDENT: f32 = 12.0;
/// A menu line's leading icon or glyph (DIP), and the gap after it.
pub(super) const MENU_ICON: f32 = 16.0;
pub(super) const MENU_GLYPH: f32 = 14.0;
pub(super) const MENU_GAP: f32 = 10.0;
/// Segoe Fluent Icons for the menus.
pub(super) const GLYPH_PIN: char = '\u{E718}';
pub(super) const GLYPH_UNPIN: char = '\u{E77A}';
pub(super) const GLYPH_SETTINGS: char = '\u{E713}';
pub(super) const GLYPH_OPEN: char = '\u{E8A7}';
pub(super) const GLYPH_TASKBAR: char = '\u{E75B}';
pub(super) const GLYPH_PAUSE: char = '\u{E769}';
pub(super) const GLYPH_PLAY: char = '\u{E768}';
pub(super) const GLYPH_REFRESH: char = '\u{E72C}';
/// The pulse the island's own Task Manager tab wears too.
pub(super) const GLYPH_TASK_MANAGER: char = '\u{E9D9}';
pub(super) const TASK_MANAGER_EXE: &str = "taskmgr.exe";

/// What a menu line does. Apps are named by group key: the list may change
/// while the menu is up.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::taskbar) enum MenuCmd {
    TogglePin(String),
    CloseAll(String),
    EndTask(String),
    Launch(String),
    Jump(JumpAction),
    Open(String),
    Run(TrayCommand),
    SetAutohide(bool),
    /// Start this program (one already running then shows itself).
    Start(String),
    /// Type with this keyboard layout.
    Language(isize),
}

pub(in crate::taskbar) struct MenuItem {
    pub(super) kind: MenuRowKind,
    pub(super) label: String,
    pub(super) glyph: Option<char>,
    pub(super) icon: Option<ID2D1Bitmap1>,
    /// The app in front, in the "more" list.
    pub(super) bold: bool,
    pub(super) cmd: Option<MenuCmd>,
}

impl MenuItem {
    pub(super) fn item(label: String, glyph: Option<char>, icon: Option<ID2D1Bitmap1>, bold: bool, cmd: MenuCmd) -> Self {
        Self { kind: MenuRowKind::Item, label, glyph, icon, bold, cmd: Some(cmd) }
    }

    pub(super) fn header(label: String) -> Self {
        Self { kind: MenuRowKind::Header, label, glyph: None, icon: None, bold: false, cmd: None }
    }

    pub(super) fn separator() -> Self {
        Self { kind: MenuRowKind::Separator, label: String::new(), glyph: None, icon: None, bold: false, cmd: None }
    }
}

pub(in crate::taskbar) fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// An open flyout and what it shows.
pub(in crate::taskbar) struct OpenFlyout {
    pub flyout: Flyout,
    /// The bar it hangs from, and its anchor (screen px).
    pub bar: usize,
    pub anchor: RectI,
    /// A windows flyout's windows, one per row.
    pub rows: Vec<isize>,
    /// A menu's lines.
    pub items: Vec<MenuItem>,
    pub menu_width: f32,
    pub hover: Option<RowHit>,
    /// Leave tracking is on.
    pub tracking: bool,
    /// The "^" flyout's icons, one per cell.
    pub tray: Vec<Icon>,
}

impl OpenFlyout {
    /// The "^" flyout with `tray`'s icons.
    pub fn tray(flyout: Flyout, bar: usize, anchor: RectI, tray: Vec<Icon>) -> OpenFlyout {
        OpenFlyout { flyout, bar, anchor, rows: Vec::new(), items: Vec::new(), menu_width: flyout::MENU_W, hover: None, tracking: false, tray }
    }

    pub(super) fn is_menu(&self) -> bool {
        matches!(self.flyout.kind, FlyoutKind::Menu(_))
    }

    pub(in crate::taskbar) fn is_overflow(&self) -> bool {
        self.flyout.kind == FlyoutKind::TrayOverflow
    }

    /// What is under a point (DIP), and the part a hover lights up.
    pub(super) fn hit(&self, x: f32, y: f32) -> Option<(RowHit, RectF)> {
        if self.is_overflow() {
            let cells = flyout::overflow_cells(self.tray.len());
            let i = flyout::menu_hit(&cells, x, y)?;
            return Some((RowHit::Open(i), cells[i]));
        }
        if self.is_menu() {
            let kinds: Vec<MenuRowKind> = self.items.iter().map(|it| it.kind).collect();
            let (rows, _) = flyout::menu_layout(&kinds, self.menu_width);
            let i = flyout::menu_hit_kinds(&rows, &kinds, x, y)?;
            return Some((RowHit::Open(i), rows[i]));
        }
        let rows = flyout::row_rects(self.rows.len(), flyout::LIST_W);
        let h = flyout::row_hit(&rows, x, y)?;
        Some((h, flyout::hit_rect(&rows, h)?))
    }
}

impl Host {
    /// One button per app, for a bar at `scale`.
    pub(in crate::taskbar) fn task_cells(&mut self, i: usize) -> Vec<TaskCell> {
        let scale = self.bars[i].monitor.scale;
        let px = icons::native_icon_px(ICON, scale);
        let large_px = LARGE_PX.max(icons::native_icon_px(ICON * 2.0, scale));
        let active = self.tasks.active();
        let groups = self.bar_groups(i);
        let mut out = Vec::with_capacity(groups.len());
        for g in &groups {
            let sources = self.icon_sources(g);
            let icon = self.icons.get(&self.dev, &g.key, &sources, px);
            let large = if self.cfg.zoom { self.icons.get_zoom(&self.dev, &g.key, &sources, px, large_px) } else { None };
            let unread = if self.cfg.badges { self.badges.count(&self.app_ids(g)) } else { 0 };
            out.push(TaskCell {
                icon,
                large,
                badge: badges::label(unread),
                running: !g.windows.is_empty(),
                active: active.is_some_and(|a| g.windows.contains(&a)),
                flashing: g.flashing,
            });
        }
        out
    }

    /// Whether each dock shows only its own screen's windows.
    pub(in crate::taskbar) fn apart(&self) -> bool {
        self.cfg.apps == BarApps::Screen && self.bars.len() > 1
    }

    /// The apps dock `i` shows, in order (a button's number is its index).
    pub(in crate::taskbar) fn bar_groups(&self, i: usize) -> Vec<Group> {
        if !self.apart() {
            return self.tasks.groups().to_vec();
        }
        let id = &self.bars[i].monitor.id;
        // A window not placed yet shows everywhere rather than nowhere.
        tasks::on_screen(self.tasks.groups(), |w| self.screens.get(&w).is_none_or(|s| s == id))
    }

    /// The ids (lower case) an app's notifications can carry.
    pub(super) fn app_ids(&self, g: &Group) -> Vec<String> {
        let pin = self.pin_entry(g).and_then(|e| match pins::pin_target(&e) {
            PinTarget::App(id) => Some(id),
            PinTarget::Path(_) => None,
        });
        let windows = g.windows.iter().filter_map(|h| self.tasks.window(*h)?.aumid.clone());
        windows.chain(pin).chain([g.key.clone()]).map(|s| s.to_lowercase()).collect()
    }

    /// The app in front has shown what it had to say.
    pub(in crate::taskbar) fn saw_active(&mut self) {
        let g = self.tasks.active().and_then(|a| self.tasks.group_of(a)).map(|k| self.tasks.groups()[k].clone());
        if let Some(g) = g {
            let ids = self.app_ids(&g);
            self.badges.saw(&ids);
        }
    }

    /// Win and a digit: app `n`, on the main dock.
    pub(in crate::taskbar) fn on_number(&mut self, n: usize, new_window: bool) {
        let Some(i) = self.main_bar() else { return };
        let Some(g) = self.bar_groups(i).get(n).cloned() else { return };
        self.close_peek();
        match tasks::number_action(&g, self.tasks.active()) {
            _ if new_window => self.launch_group(&g),
            TaskClick::Launch | TaskClick::Choose => self.launch_group(&g),
            TaskClick::Activate(h) => winwatch::activate(h),
            TaskClick::Minimize(h) => winwatch::minimize(h),
        }
    }

    /// A left click on app `g` (anchor: its button on screen, for the
    /// windows flyout).
    pub(in crate::taskbar) fn click_task(&mut self, i: usize, g: usize, anchor: Option<RectI>) {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return };
        match click_action(&group, self.tasks.active(), winwatch::is_minimised) {
            TaskClick::Launch => self.launch_group(&group),
            TaskClick::Activate(h) => winwatch::activate(h),
            TaskClick::Minimize(h) => winwatch::minimize(h),
            TaskClick::Choose => {
                // More windows than fit as previews are listed instead.
                if let Some(a) = anchor
                    && !(g < self.bars[i].shown_tasks() && self.show_peek(i, g))
                {
                    self.toggle_windows_flyout(i, &group.key, a);
                }
            }
        }
    }

    /// Saves one of the dock's settings; the change arrives with the config.
    pub(in crate::taskbar) fn save(&self, key: &str, value: &str) {
        if let Err(e) = save_key("taskbar", key, value) {
            log::debug(&format!("taskbar: {e}"));
        }
    }

    /// Saves the pins and shows them at once (the config reload that
    /// follows then changes nothing).
    pub(in crate::taskbar) fn set_pinned(&mut self, list: Vec<String>) {
        if let Err(e) = save_key("taskbar", "pinned", &toml_array(&list)) {
            log::debug(&format!("taskbar: {e}"));
            return;
        }
        self.cfg.pinned = Some(list);
        self.load_pins();
        self.redraw_all();
    }

    /// The tip of app button `g`: its window's title, or how many it has.
    pub(in crate::taskbar) fn task_tip(&self, i: usize, g: usize) -> String {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return String::new() };
        let name = self.group_name(&group);
        match group.windows.as_slice() {
            [] => name,
            [one] => self.tasks.window(*one).map(|w| w.title.clone()).filter(|t| !t.is_empty()).unwrap_or(name),
            many => trf("{} — {} windows", &[&name, &many.len()]),
        }
    }
}
