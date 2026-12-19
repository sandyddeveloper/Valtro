//! Glass context menus for app buttons, "more", language, tray, and dock.

use super::menu_lines::{DockLine, TaskLine, dock_lines, section_title, task_lines, windows_offers_end_task};
use super::{GLYPH_OPEN, HEADER_TEXT, MENU_GAP, MENU_GLYPH, MENU_ICON, MenuCmd, MenuItem, OpenFlyout, ROW_INDENT, ROW_TEXT, SEP_ALPHA, now_ms};
use crate::config::{BarHide, Rgba};
use crate::i18n::tr;
use crate::layout::{RectF, RectI};
use crate::log;
use crate::taskbar::bar::BarHit;
use crate::taskbar::flyout::{self, Flyout, FlyoutKind, MenuOf, MenuRowKind};
use crate::taskbar::jumplist::{self, JumpSection};
use crate::taskbar::tasks::Group;
use crate::taskbar::tray::host::Icon;
use crate::taskbar::{Host, enabled, geometry, icons, lang, paused, winwatch};
use crate::ui::painter::{Align, TextStyle};

fn fit_sections(sections: Vec<JumpSection>, anchor: Option<RectI>, mon_rect: RectI, scale: f32, bar_side: geometry::Side, fixed_items: usize) -> Vec<JumpSection> {
    let section_meta: Vec<(usize, bool, bool)> = sections.iter().map(|s| (s.items.len(), s.title == "Tasks", !s.title.is_empty())).collect();
    let keep = match anchor {
        Some(a) => {
            let max_h = flyout::menu_max_height(a, mon_rect, scale, bar_side);
            flyout::fit_jump_sections(&section_meta, fixed_items, max_h)
        }
        None => section_meta.iter().map(|s| s.0).collect(),
    };
    sections
        .into_iter()
        .zip(keep)
        .filter_map(|(mut s, k)| (k > 0).then(|| { s.items.truncate(k); s }))
        .collect()
}

impl Host {
    /// Right click on app `g`: Jump List (if any), launch new window, pin or
    /// unpin, and close its windows.
    pub(in crate::taskbar) fn task_menu(&mut self, i: usize, g: usize) {
        let Some(group) = self.bar_groups(i).get(g).cloned() else { return };
        let key = group.key.clone();
        let jl = jumplist::load_for_group(self.first_window(&group), self.pin_entry(&group).as_deref());
        // The icons have their own time: a slow list doesn't take it.
        let deadline = std::time::Instant::now() + jumplist::LOAD_BUDGET;
        let anchor = self.bars[i].part_on_screen(BarHit::Task(g));
        let base_lines = task_lines(group.pin.is_some(), group.windows.len(), windows_offers_end_task());
        let b = &self.bars[i];
        let fitted = fit_sections(jl.sections, anchor, b.monitor.rect, b.monitor.scale, b.side, 1 + base_lines.len());
        let has_jump = !fitted.is_empty();
        let icon_px = icons::native_icon_px(MENU_ICON, self.bars[i].monitor.scale);
        let app_icon = self.icons.get(&self.dev, &group.key, &self.icon_sources(&group), icon_px);

        let mut items = Vec::new();
        for (idx, section) in fitted.into_iter().enumerate() {
            if idx > 0 {
                items.push(MenuItem::separator());
            }
            if !section.title.is_empty() {
                items.push(MenuItem::header(section_title(&section.title)));
            }
            for item in section.items {
                let icon = (std::time::Instant::now() < deadline)
                    .then(|| jumplist::load_item_icon(&self.dev, &item, icon_px))
                    .flatten()
                    .or_else(|| app_icon.clone());
                items.push(MenuItem::item(item.label, None, icon, false, MenuCmd::Jump(item.action)));
            }
        }
        if has_jump {
            items.push(MenuItem::separator());
        }
        items.push(MenuItem::item(self.app_menu_name(&group), None, app_icon, false, MenuCmd::Launch(key.clone())));
        for l in base_lines {
            let cmd = match l {
                TaskLine::Pin | TaskLine::Unpin => MenuCmd::TogglePin(key.clone()),
                TaskLine::CloseOne | TaskLine::CloseAll => MenuCmd::CloseAll(key.clone()),
                TaskLine::EndTask => MenuCmd::EndTask(key.clone()),
            };
            items.push(MenuItem::item(tr(l.label()).to_string(), Some(l.glyph()), None, false, cmd));
        }

        let width = if has_jump { flyout::MENU_TASK_W } else { flyout::MENU_W };
        self.toggle_menu(i, MenuOf::Task(key), items, anchor, width);
    }

    /// The apps that didn't fit, with their icons; picking one acts like a
    /// click on it.
    pub(in crate::taskbar) fn more_menu(&mut self, i: usize) {
        let shown = self.bars[i].shown_tasks();
        let hidden: Vec<Group> = self.bar_groups(i).into_iter().skip(shown).collect();
        if hidden.is_empty() {
            return;
        }
        let px = icons::native_icon_px(MENU_ICON, self.bars[i].monitor.scale);
        let active = self.tasks.active();
        let mut items = Vec::with_capacity(hidden.len());
        for g in &hidden {
            let sources = self.icon_sources(g);
            let icon = self.icons.get(&self.dev, &g.key, &sources, px);
            items.push(MenuItem::item(
                self.group_name(g),
                None,
                icon,
                active.is_some_and(|a| g.windows.contains(&a)),
                MenuCmd::Open(g.key.clone()),
            ));
        }
        let anchor = self.bars[i].part_on_screen(BarHit::More);
        self.toggle_menu(i, MenuOf::More, items, anchor, flyout::MENU_W);
    }

    /// The keyboard languages, the one in use in bold; picking one switches.
    pub(in crate::taskbar) fn lang_menu(&mut self, i: usize) {
        // The menu takes the focus: the switch goes to the app in front now.
        let front = winwatch::foreground().filter(|h| !self.is_ours(*h)).or(self.front);
        self.lang_target = front.unwrap_or_default();
        let items = lang::rows(&lang::installed(), lang::current_hkl())
            .into_iter()
            .map(|(hkl, label, bold)| MenuItem::item(label, None, None, bold, MenuCmd::Language(hkl)))
            .collect();
        let anchor = self.bars[i].part_on_screen(BarHit::Lang);
        self.toggle_menu(i, MenuOf::Lang, items, anchor, flyout::MENU_W);
    }

    /// Right click on the dock itself, at (`x`, `y`) in bar `i` (client px).
    /// PixelPerch's own commands are here as well as on the tray icon, so the
    /// icon can be hidden without losing Settings, Pause, Restart and Quit.
    pub(in crate::taskbar) fn dock_menu(&mut self, i: usize, x: i32, y: i32) {
        let hides = self.cfg.hiding() != BarHide::Off;
        let update = matches!(crate::update::status(), crate::update::Status::Ready(_));
        let items = dock_lines(paused(), hides, enabled(), update)
            .into_iter()
            .map(|l| MenuItem::item(tr(l.label()).into(), l.glyph(), None, l == DockLine::Update, l.cmd()))
            .collect();
        let b = &self.bars[i];
        let anchor = geometry::pointer_anchor(b.rect, b.rect.left + x, b.rect.top + y, b.side.is_vertical());
        self.toggle_menu(i, MenuOf::Dock, items, Some(anchor), flyout::MENU_W);
    }

    /// Right click on a tray icon whose app can't be reached for its own menu.
    pub(in crate::taskbar) fn silent_menu(&mut self, i: usize, icon: &Icon, anchor: Option<RectI>) {
        let open = MenuItem::item(tr("Open").into(), Some(GLYPH_OPEN), None, false, MenuCmd::Start(icon.exe.clone()));
        self.toggle_menu(i, MenuOf::Tray(icon.id), vec![open], anchor, flyout::MENU_W);
    }

    /// Opens a glass menu beside `anchor`, or closes it when it's already
    /// open (or only just closed).
    fn toggle_menu(&mut self, i: usize, of: MenuOf, items: Vec<MenuItem>, anchor: Option<RectI>, width: f32) {
        let Some(anchor) = anchor else { return };
        let kind = FlyoutKind::Menu(of);
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        let kinds: Vec<MenuRowKind> = items.iter().map(|it| it.kind).collect();
        let (_, size) = flyout::menu_layout(&kinds, width);
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &self.bars[i].monitor, self.bars[i].side, size) {
            Ok(f) => {
                let open = OpenFlyout { flyout: f, bar: i, anchor, rows: Vec::new(), items, menu_width: width, hover: None, tracking: false, tray: Vec::new() };
                self.draw_menu(&open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("taskbar menu failed: {e}")),
        }
    }

    fn draw_menu(&self, f: &OpenFlyout) {
        let kinds: Vec<MenuRowKind> = f.items.iter().map(|it| it.kind).collect();
        let (rows, _) = flyout::menu_layout(&kinds, f.menu_width);
        let theme = &self.theme;
        let res = f.flyout.draw(&self.dev, &self.text, theme, |p| {
            for (r, it) in rows.iter().zip(&f.items) {
                match it.kind {
                    MenuRowKind::Header => {
                        let st = TextStyle { size: HEADER_TEXT, weight: 600, color: theme.subtext, align: Align::Left, ..TextStyle::default() };
                        p.text(&it.label, RectF { x: r.x + ROW_INDENT, y: r.y + 3.0, w: r.w - 2.0 * ROW_INDENT, h: r.h - 3.0 }, &st);
                    }
                    MenuRowKind::Separator => {
                        let line = RectF { x: r.x + ROW_INDENT, y: r.y + (r.h - 1.0) / 2.0, w: r.w - 2.0 * ROW_INDENT, h: 1.0 };
                        p.round_rect(line, 0.0, Rgba(theme.text.0, theme.text.1, theme.text.2, SEP_ALPHA));
                    }
                    MenuRowKind::Item => {
                        let lead = RectF { x: r.x + ROW_INDENT, y: r.y + (r.h - MENU_ICON) / 2.0, w: MENU_ICON, h: MENU_ICON };
                        if let Some(bmp) = &it.icon {
                            p.crisp_image(bmp, lead);
                        } else if let Some(g) = it.glyph {
                            p.icon(g, lead, MENU_GLYPH, theme.text);
                        }
                        let st = TextStyle { size: ROW_TEXT, weight: if it.bold { 600 } else { 400 }, color: theme.text, align: Align::Left, ..TextStyle::default() };
                        let tx = lead.x + MENU_ICON + MENU_GAP;
                        p.text(&it.label, RectF { x: tx, w: r.x + r.w - tx - ROW_INDENT, ..*r }, &st);
                    }
                }
            }
        });
        if let Err(e) = res {
            log::debug(&format!("taskbar menu draw failed: {e}"));
        }
    }
}
