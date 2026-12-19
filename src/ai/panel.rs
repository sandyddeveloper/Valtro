//! A tile for every assistant the user keeps (#27), with drag-to-reorder.

use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};

use super::motion::{Drag, Motion, tile};
use super::prompts::{PromptAction, PromptBar, copy_and_prefill};
use super::{Face, Tile, reordered, tiles};
use crate::config::Rgba;
use crate::controls::system;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::brand::Brands;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

pub(super) const RADIUS: f32 = 16.0;
const DRAG_START_DIP: f32 = 6.0;
const FRAME_MS: u32 = 16;

pub struct AiPanel {
    pub(super) brands: Brands,
    pub(super) tiles: Vec<Tile>,
    pub(super) area: Option<RectF>,
    pub(super) drag: Option<Drag>,
    pub(super) floating: Option<String>,
    pub(super) motion: HashMap<String, Motion>,
    pub(super) last_step: Option<Instant>,
    pub(super) animating: bool,
    pub(super) prompts: PromptBar,
}

impl Default for AiPanel {
    fn default() -> Self {
        Self {
            brands: Brands::default(),
            tiles: tiles(&Default::default()),
            area: None,
            drag: None,
            floating: None,
            motion: HashMap::new(),
            last_step: None,
            animating: false,
            prompts: PromptBar::default(),
        }
    }
}

impl AiPanel {
    fn open_tile(&self, index: usize, ctx: &mut Ctx) {
        if let Some(item) = self.tiles.get(index) {
            let url = copy_and_prefill(ctx.hwnd, &item.target, &self.prompts.input.text);
            if super::is_site(&item.target) {
                system::open(&url);
            } else if super::opens(&item.target) && !crate::taskbar::pins::invoke_item(&item.target) {
                crate::log::debug("ai: the app did not start");
            }
            ctx.tx.send(AppEvent::CloseIsland);
        }
    }
}

impl Panel for AiPanel {
    fn id(&self) -> PanelId {
        PanelId::Ai
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.prompts.load();
        self.tiles = tiles(&ctx.cfg.ai);
        self.drag = None;
        self.reset_motion();
        if self.tiles.iter().any(|item| matches!(item.face, Face::App(_))) {
            crate::ui::app_icons::start(ctx.tx.clone());
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.prompts.input.release();
        self.cancel_drag();
        self.reset_motion();
    }

    fn holds_open(&self) -> bool {
        self.prompts.input.active()
    }

    fn on_char(&mut self, c: char, _ctx: &mut Ctx) -> bool {
        if !self.prompts.input.active() {
            return false;
        }
        self.prompts.input.type_char(c);
        true
    }

    fn on_key(&mut self, key: VIRTUAL_KEY, _ctx: &mut Ctx) -> bool {
        if !self.prompts.input.active() {
            return false;
        }
        if key == VK_ESCAPE {
            self.prompts.input.release();
            return true;
        }
        if key == VK_RETURN {
            self.prompts.save_snippet();
            self.prompts.input.release();
            return true;
        }
        false
    }

    fn tick_ms(&self) -> Option<u32> {
        self.animating.then_some(FRAME_MS)
    }

    fn holds_open(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.active)
    }

    fn on_press(&mut self, x: f32, y: f32, _ctx: &mut Ctx) -> bool {
        if self.tiles.len() <= 1 || crate::ui::touch::from_finger() {
            return false;
        }
        let Some(area) = self.area else { return false };
        let count = self.tiles.len();
        let Some(index) = (0..count).find(|&idx| tile(idx, count, area).contains(x, y)) else { return false };
        let key = self.tiles[index].key.clone();
        let slot = tile(index, count, area);
        let (rx, ry) = self.motion.get(&key).map_or((slot.x, slot.y), |state| (state.x.pos, state.y.pos));
        let before = self.tiles.iter().map(|item| item.key.clone()).collect();
        self.drag = Some(Drag { key, index, before, origin: (x, y), grab: (x - rx, y - ry), pointer: (x, y), active: false });
        true
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        let Some(area) = self.area else { return };
        let Some(drag) = self.drag.as_mut() else { return };
        drag.pointer = (x, y);
        if !drag.active && (x - drag.origin.0).hypot(y - drag.origin.1) >= DRAG_START_DIP {
            drag.active = true;
            let key = drag.key.clone();
            let count = self.tiles.len();
            for (idx, item) in self.tiles.iter().enumerate() {
                let slot = tile(idx, count, area);
                self.motion.entry(item.key.clone()).or_insert_with(|| Motion::at(slot.x, slot.y));
            }
            self.floating = Some(key);
            self.last_step = Some(Instant::now());
            self.animating = crate::ui::hover::animations_on();
        }
        self.update_drag_order(area);
    }

    fn on_press_end(&mut self, let_go: bool, ctx: &mut Ctx) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        if !drag.active {
            if let_go
                && let Some(area) = self.area
                && tile(drag.index, self.tiles.len(), area).contains(drag.pointer.0, drag.pointer.1)
            {
                self.open_tile(drag.index, ctx);
            }
            return false;
        }
        let animate = crate::ui::hover::animations_on();
        self.floating = Some(drag.key);
        self.last_step = if animate { Some(self.last_step.unwrap_or_else(Instant::now)) } else { None };
        self.animating = animate;
        if !let_go {
            self.restore_order(&drag.before);
            return true;
        }
        let shown: Vec<String> = self.tiles.iter().map(|item| item.key.clone()).collect();
        if shown != drag.before {
            let order = reordered(&ctx.cfg.ai.order, &shown);
            let toml = crate::settings::edit::toml_array(&order);
            match crate::settings::edit::save_key("ai", "order", &toml) {
                Ok(_) => {
                    crate::settings::window::reread();
                    ctx.tx.send(AppEvent::ConfigChanged);
                }
                Err(err) => crate::log::debug(&err),
            }
        }
        true
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let grid = self.prompts.draw(p, area, hits);
        if self.area.is_some_and(|prev| !super::motion::same_area(prev, grid)) {
            self.motion.clear();
            self.floating = self.drag.as_ref().filter(|drag| drag.active).map(|drag| drag.key.clone());
        }
        self.area = Some(grid);

        let animate = crate::ui::hover::animations_on();
        let now = Instant::now();
        let dt = self.last_step.map_or(0.0, |prev| now.duration_since(prev).as_secs_f32());
        self.step_motion(grid, dt, animate);
        self.last_step = self.animating.then_some(now);

        let theme = p.theme.clone();
        let count = self.tiles.len();
        let is_dragging = self.drag.as_ref().is_some_and(|drag| drag.active);
        let floating_key = self.floating.clone();

        if let Some(drag) = self.drag.as_ref().filter(|drag| drag.active) {
            let lift = self.motion.get(&drag.key).map_or(1.0, |state| state.lift.pos).clamp(0.0, 1.0);
            if lift > 0.01 && drag.index < count {
                let slot = tile(drag.index, count, grid);
                p.round_rect(slot, RADIUS, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, (16.0 * lift).round() as u8));
                p.round_rect_stroke(slot, RADIUS, 1.25, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, (96.0 * lift).round() as u8));
            }
        }

        let mut floating_draw: Option<(usize, RectF, f32)> = None;
        for idx in 0..count {
            let slot = tile(idx, count, grid);
            let key = &self.tiles[idx].key;
            let (rect, lift) = match self.motion.get(key) {
                Some(state) => (RectF { x: state.x.pos, y: state.y.pos, w: slot.w, h: slot.h }, state.lift.pos),
                None => (slot, 0.0),
            };
            if floating_key.as_deref() == Some(key.as_str()) {
                floating_draw = Some((idx, rect, lift));
            } else {
                let item = self.tiles[idx].clone();
                self.draw_tile(p, &theme, &item, rect, lift);
            }
            if !is_dragging {
                hits.push(HitRegion { rect: slot, action: Action::Ai(idx), drag: false });
            }
        }

        if let Some((idx, rect, lift)) = floating_draw {
            let item = self.tiles[idx].clone();
            self.draw_tile(p, &theme, &item, rect, lift);
        }
    }

    fn on_action(&mut self, action: &Action, ctx: &mut Ctx) -> bool {
        match action {
            Action::Ai(index) => {
                self.open_tile(*index, ctx);
            }
            Action::AiPrompt(pa) => match pa {
                PromptAction::Focus => self.prompts.input.focus(ctx.hwnd),
                PromptAction::Save => { return self.prompts.save_snippet(); }
                PromptAction::Clear => {
                    self.prompts.input.text.clear();
                    return true;
                }
                PromptAction::Use(idx) => {
                    if let Some(s) = self.prompts.snippets.get(*idx) {
                        self.prompts.input.text = s.clone();
                        return true;
                    }
                }
                PromptAction::Remove(idx) => {
                    self.prompts.remove_snippet(*idx);
                    return true;
                }
            },
            _ => {}
        }
        false
    }

    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }
}
