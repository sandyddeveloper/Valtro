//! The Notifications tab: what Windows' notification centre holds, grouped
//! by app. Click opens the app, × dismisses (in Windows too).

use super::actions::{Access, unread_badge};
use super::history::HistoryStore;
use super::listener::{Listener, has_package_identity};
use super::render::{Card, DANGER, WHEEL_STEP, card_at};
use super::store::NotifStore;
use super::swipe::{Lift, Swipe};
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::setup::identity::Outcome;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

const GLYPH_DOT: char = '\u{E91F}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotifTab {
    #[default]
    Live,
    History,
}

/// User actions emitted by the Notifications panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotifAction {
    Open(u32),
    Dismiss(u32),
    DismissAll,
    /// Never pop up this item's app again.
    Mute(u32),
    /// Switch between active Windows items and persisted History.
    Tab(NotifTab),
    /// Remove a single persisted History record by `(id, at_ms)`.
    RemoveHistory(u32, i64),
    /// Get the identity Windows asks for.
    SetUp,
}

/// Dynamic Island panel mirroring Windows toast notifications grouped by app.
pub struct NotifPanel {
    pub(super) store: NotifStore,
    pub(super) history: HistoryStore,
    pub(super) tab: NotifTab,
    pub(super) access: Access,
    pub(super) listener: Option<Listener>,
    pub(super) primed: bool,
    /// New notifications since the tab was last open.
    pub(super) unread: usize,
    pub(super) is_open: bool,
    pub(super) scroll: f32,
    pub(super) clear_armed: Option<u64>,
    pub(super) popups: Vec<PopupKind>,
    /// A card being pressed or swiped (#73).
    pub(super) swipe: Option<Swipe>,
    /// The cards in view as last drawn, to find the one pressed.
    pub(super) cards: Vec<Card>,
}

impl NotifPanel {
    pub fn new(ctx_tx: &EventSender) -> Self {
        let identity = has_package_identity();
        if identity {
            crate::ui::app_icons::start(ctx_tx.clone());
        }
        let mut history = HistoryStore::default();
        history.load(data_dir().join("notif_history.json"));
        NotifPanel {
            store: NotifStore::default(),
            history,
            tab: NotifTab::Live,
            access: if identity { Access::Waiting } else { Access::NoIdentity },
            listener: identity.then(|| Listener::start(ctx_tx.clone())),
            primed: false,
            unread: 0,
            is_open: false,
            scroll: 0.0,
            clear_armed: None,
            popups: Vec::new(),
            swipe: None,
            cards: Vec::new(),
        }
    }
}

impl Panel for NotifPanel {
    fn id(&self) -> PanelId {
        PanelId::Notifications
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.is_open = true;
        self.unread = 0;
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.is_open = false;
        self.clear_armed = None;
        self.swipe = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.draw_panel(p, area, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Notif(a) = a else { return false };
        match *a {
            NotifAction::Open(id) => self.open(id),
            NotifAction::Dismiss(id) => self.dismiss(id),
            NotifAction::Mute(id) => return self.mute(id, ctx),
            NotifAction::Tab(t) => { self.tab = t; self.scroll = 0.0; self.clear_armed = None; }
            NotifAction::RemoveHistory(id, at_ms) => self.history.remove(id, at_ms),
            NotifAction::SetUp => self.start_setup(ctx),
            NotifAction::DismissAll => self.dismiss_all(),
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::NotificationAccess(ok) => {
                self.access = if *ok { Access::Allowed } else { Access::Denied };
                true
            }
            AppEvent::Identity(how) if *how != Outcome::Done => {
                self.access = Access::NoIdentity;
                true
            }
            AppEvent::Notifications(items) if ctx.cfg.notifications.enabled => {
                self.access = Access::Allowed;
                self.take_list(items, ctx);
                true
            }
            _ => false,
        }
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }

    fn on_visibility(&mut self, visible: bool) {
        if let Some(l) = &self.listener {
            l.set_active(visible);
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    /// A press on a card, not on its buttons, may become a swipe (#73).
    fn on_press(&mut self, x: f32, y: f32, _ctx: &mut Ctx) -> bool {
        self.swipe = card_at(&self.cards, x, y).map(|c| Swipe::start(c.id, x, y, c.whole.w, self.scroll));
        self.swipe.is_some()
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        if let Some(s) = &mut self.swipe {
            s.move_to(x, y);
            if let Some(to) = s.scroll() {
                self.scroll = to;
            }
        }
    }

    fn on_press_end(&mut self, let_go: bool, _ctx: &mut Ctx) -> bool {
        let Some(s) = self.swipe.take() else { return false };
        if let_go {
            match s.end() {
                Lift::Tap(id) => self.open(id),
                Lift::Dismiss(id) => self.dismiss(id),
                Lift::Back => {}
            }
        }
        true
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        unread_badge(self.unread).map(|n| StripIndicator { glyph: GLYPH_DOT, color: DANGER, badge: Some(n) })
    }
}
