//! Search query updates, ranking refresh, icon fetching, and result launching.

use super::super::shell::show_in_folder;
use super::super::{Target, rank};
use super::launch::{copy_answer, open};
use super::render::icon_of;
use super::{ICON_PX, MOST_ICONS, SearchPanel};
use crate::events::AppEvent;
use crate::panels::Ctx;

impl SearchPanel {
    pub(super) fn look(&mut self) {
        self.asked += 1;
        if let Some(i) = &self.index {
            i.ask(self.asked, &self.field.text);
        }
        let text = self.field.text.clone();
        self.files.retain(|p| super::super::score(super::super::split_path(p).0, &text).is_some());
        self.selected = 0;
        self.web_meant = false;
        self.refresh();
    }

    pub(super) fn refresh(&mut self) {
        self.failed = false;
        let was = self.found.get(self.selected).filter(|_| self.selected > 0).cloned();
        self.found = if self.shows_recent() { self.recent.list().to_vec() } else { rank(&self.apps, &self.files, &self.field.text) };
        self.selected = was.and_then(|w| self.found.iter().position(|f| *f == w)).unwrap_or(0);
        self.seen = usize::MAX;
        self.want_icons();
    }

    pub(super) fn shows_recent(&self) -> bool {
        self.field.text.trim().is_empty()
    }

    fn want_icons(&mut self) {
        let Some(shell) = &self.shell else { return };
        if self.icons.len() > MOST_ICONS {
            self.icons.clear();
            self.icons_asked.clear();
        }
        for of in self.found.iter().filter_map(|f| icon_of(&f.target)) {
            if self.icons_asked.insert(of.clone()) {
                shell.icon(&of, ICON_PX);
            }
        }
    }

    pub(super) fn run(&mut self, i: usize, show: bool, ctx: &Ctx) {
        let Some(f) = self.found.get(i).cloned() else { return };
        let opened = match &f.target {
            Target::File(path) if show => {
                show_in_folder(path);
                true
            }
            Target::Answer(answer) | Target::Color(_, answer) => copy_answer(answer, ctx.hwnd),
            Target::PhoneFile { id, name, size } => {
                crate::phone::pull_file(id.clone(), name.clone(), *size, true, ctx.cfg.phone.download_dir.clone(), ctx.tx.clone());
                true
            }
            Target::TodoItem(id) => {
                let mut st = crate::todo::store::TodoStore::default();
                st.load(crate::config::data_dir().join("todos.json"));
                let done = st.toggle_by_id(*id, crate::calendar::remind::now()).unwrap_or(false);
                if done { crate::todo::sticky::celebrate_completion(f.name.clone()); }
                ctx.tx.send(AppEvent::TodoChanged);
                true
            }
            Target::NoteItem(id) => {
                crate::notes::desktop_modal::open_note(*id);
                true
            }
            Target::Tab(id) => {
                ctx.tx.send(AppEvent::OpenTab(*id));
                self.recent.add(&f);
                self.field.let_go();
                self.selected = i;
                self.failed = false;
                return;
            }
            Target::Command(cmd) => super::super::palette::execute(*cmd, ctx),
            t => open(t, &f.name),
        };
        self.selected = i;
        self.failed = !opened;
        if opened {
            self.recent.add(&f);
            self.field.let_go();
            ctx.tx.send(AppEvent::CloseIsland);
        }
    }

    pub(super) fn enter(&mut self, show: bool, ctx: &Ctx) {
        if self.waits_for_word() {
            self.web_meant = true;
        } else {
            self.run(self.selected, show, ctx);
        }
    }

    pub(super) fn waits_for_word(&self) -> bool {
        !self.web_meant && self.found.get(self.selected).is_some_and(|f| matches!(f.target, Target::Web(_)))
    }
}
