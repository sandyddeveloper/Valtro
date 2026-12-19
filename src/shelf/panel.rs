//! The File shelf tab: state management and `Panel` implementation.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE};

use super::render::{GAP, GLYPH_SHELF, HEAD, PROGRESS_H, RADIUS, TILE_H, faint, sign, zones};
use super::{Item, News, Shelf, look, same, with, without_moved};
use crate::clipboard::dragout::{self, DragPayload};
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::image::upload_pbgra;
use crate::search::shell::show_in_folder;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;
use crate::{kept, log, tools};

const MOVED_AFTER: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq)]
pub enum ShelfAction {
    Show(String),
    Drag(String),
    Remove(String),
    All,
    DragAll,
    Moves(bool),
    SendPhone,
    Clear,
}

#[derive(Default)]
pub struct ShelfPanel {
    pub(super) items: Vec<Item>,
    pub(super) moves: bool,
    pub(super) file: Option<PathBuf>,
    pub(super) pictures: HashMap<String, ID2D1Bitmap1>,
    pub(super) gone: HashSet<String>,
    pub(super) dragged: Option<bool>,
    pub(super) at: (f32, f32),
    pub(super) area: RectF,
    pub(super) scroll: f32,
    pub(super) trouble: Option<&'static str>,
    pub(super) transfer: Option<(String, u64, u64)>,
    pub(super) phone_note: Option<String>,
}

impl ShelfPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn load(&mut self, file: PathBuf) {
        if self.file.is_none() {
            Shelf { items: self.items, moves: self.moves } = kept::load(&file);
            self.file = Some(file);
        }
    }

    fn set(&mut self, items: Vec<Item>) {
        if items == self.items {
            return;
        }
        self.items = items;
        self.pictures.retain(|p, _| self.items.iter().any(|i| i.path == *p));
        self.save();
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = kept::save(file, &Shelf { items: self.items.clone(), moves: self.moves }) {
            log::debug(&format!("keeping the shelf failed: {e}"));
        }
    }

    fn look(&self, wait: Duration, tx: &EventSender) {
        if self.items.is_empty() {
            return;
        }
        let all: Vec<String> = self.items.iter().map(|i| i.path.clone()).collect();
        let bare = all.iter().filter(|p| !self.pictures.contains_key(*p)).cloned().collect();
        look(all, bare, wait, tx.clone());
    }

    pub(super) fn for_tools(&self, convert: bool) -> bool {
        zones(self.area, convert).1.is_some_and(|z| z.contains(self.at.0, self.at.1))
    }

    pub(super) fn take(&mut self, files: &[String]) {
        let (items, all) = with(&self.items, files);
        self.trouble = (!all).then_some(k!("The shelf is full"));
        self.gone.retain(|g| !files.contains(g));
        self.set(items);
    }

    fn drag(&mut self, files: Vec<String>, tx: &EventSender) {
        let files: Vec<String> = files.into_iter().filter(|f| !self.gone.contains(f)).collect();
        if files.is_empty() {
            return;
        }
        self.trouble = None;
        let ours = |i: &Item| files.iter().any(|f| same(f, &i.path));
        match dragout::drag(DragPayload::Files(&files), if self.moves { dragout::MOVE } else { DROPEFFECT_COPY }) {
            Ok(Some(DROPEFFECT_NONE)) => {
                let items = self.items.iter().map(|i| Item { out: i.out || ours(i), ..i.clone() }).collect();
                self.set(items);
                self.look(MOVED_AFTER, tx);
            }
            Ok(None) => {}
            Ok(_) if !self.moves => {}
            Ok(Some(_)) => {
                let items = self.items.iter().filter(|i| !ours(i)).cloned().collect();
                self.set(items);
            }
            Err(e) => log::debug(&format!("drag out of the shelf failed: {e}")),
        }
    }
}

impl Panel for ShelfPanel {
    fn id(&self) -> PanelId {
        PanelId::Shelf
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.load(data_dir().join("shelf.json"));
        self.look(Duration::ZERO, ctx.tx);
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.dragged = None;
        self.trouble = None;
        self.phone_note = None;
        self.scroll = 0.0;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.area = area;
        if let Some(convert) = self.dragged {
            self.draw_zones(p, area, convert);
            return;
        }
        if self.items.is_empty() {
            let theme = p.theme.clone();
            p.round_rect(area, RADIUS, faint(theme.text, 0x0C));
            sign(p, area, GLYPH_SHELF, theme.subtext, tr("Drop files here"), tr("Then go to another folder or app and drag them out again"));
            return;
        }
        self.draw_head(p, RectF { h: HEAD, ..area }, hits);
        let top_extra = if self.transfer.is_some() || self.phone_note.is_some() {
            self.draw_transfer(p, RectF { y: area.y + HEAD + 6.0, h: PROGRESS_H, ..area });
            PROGRESS_H + 8.0
        } else {
            0.0
        };
        let tiles_y = area.y + HEAD + 8.0 + top_extra;
        self.draw_tiles(p, RectF { y: tiles_y, h: (area.y + area.h - tiles_y).max(0.0), ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Shelf(a) = a else { return false };
        match a {
            ShelfAction::Show(path) => {
                if !self.gone.contains(path) {
                    show_in_folder(path);
                }
            }
            ShelfAction::Drag(path) => self.drag(vec![path.clone()], ctx.tx),
            ShelfAction::DragAll => self.drag(self.items.iter().map(|i| i.path.clone()).collect(), ctx.tx),
            ShelfAction::Remove(path) => {
                let items = self.items.iter().filter(|i| i.path != *path).cloned().collect();
                self.trouble = None;
                self.set(items);
            }
            ShelfAction::Moves(on) => {
                self.moves = *on;
                self.trouble = None;
                self.save();
            }
            ShelfAction::All => self.trouble = Some(k!("Hold it down and drag")),
            ShelfAction::SendPhone => {
                let paths: Vec<PathBuf> = self.items.iter().map(|i| PathBuf::from(&i.path)).filter(|p| p.exists()).collect();
                if !paths.is_empty() {
                    self.phone_note = None;
                    crate::phone::send_files(paths, ctx.cfg.phone.auto_open_files, ctx.tx.clone());
                    self.trouble = Some(k!("Sending to phone…"));
                }
            }
            ShelfAction::Clear => {
                self.trouble = None;
                self.set(Vec::new());
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        if let AppEvent::Phone(pn) = e {
            match pn {
                crate::phone::PhoneNews::TransferProgress { name, done, total, sending: true } => {
                    self.trouble = None;
                    self.phone_note = None;
                    self.transfer = Some((name.clone(), *done, *total));
                    return true;
                }
                crate::phone::PhoneNews::FileSent { count, trouble } => {
                    self.transfer = None;
                    self.trouble = None;
                    self.phone_note = Some(trouble.clone().unwrap_or_else(|| crate::i18n::trf("Sent {} file(s) to phone", &[count])));
                    return true;
                }
                crate::phone::PhoneNews::TransferTrouble(msg) => {
                    self.transfer = None;
                    self.trouble = None;
                    self.phone_note = Some(msg.clone());
                    return true;
                }
                _ => return false,
            }
        }
        let AppEvent::Shelf(news) = e else { return false };
        match news {
            News::Over { convert, .. } => self.dragged = Some(*convert),
            News::Left => return self.dragged.take().is_some(),
            News::Dropped { files, convert, .. } => {
                self.dragged = None;
                if self.for_tools(*convert) {
                    ctx.tx.send(AppEvent::Tool(tools::News::Files(files.clone())));
                    return true;
                }
                self.load(data_dir().join("shelf.json"));
                self.take(files);
                self.look(Duration::ZERO, ctx.tx);
            }
            News::Looked(looked) => {
                self.gone = looked.iter().filter(|(_, there)| !there).map(|(p, _)| p.clone()).collect();
                let items = without_moved(&self.items, looked);
                self.set(items);
            }
            News::Picture { of, size, pixels } => match upload_pbgra(ctx.dev, size.0, size.1, pixels) {
                Ok(b) => {
                    self.pictures.insert(of.clone(), b);
                }
                Err(e) => log::debug(&format!("shelf picture failed: {e}")),
            },
        }
        true
    }

    fn on_hover(&mut self, x: f32, y: f32) {
        self.at = (x, y);
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * (TILE_H + GAP);
        true
    }
}
