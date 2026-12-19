//! Hover highlight resolver matching cursor position against drawn shapes and hit regions.

use crate::layout::RectF;
use crate::ui::hit::{HitRegion, drag_out};

const RADIUS: f32 = 9.0;
const COVERS: f32 = 0.4;

/// A rounded shape recorded during Direct2D rendering for hover highlight matching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: RectF,
    pub radius: f32,
    pub meant: bool,
}

fn hoverable(r: &HitRegion, area: RectF) -> bool {
    if r.drag && drag_out(&r.action).is_none() {
        return false;
    }
    let (w, h) = (r.rect.w, r.rect.h);
    w >= 10.0 && h >= 10.0 && h <= 110.0 && w * h <= 0.3 * area.w * area.h
}

/// Computes the target highlight `(rect, radius)` under `(x, y)`.
pub fn target(hits: &[HitRegion], shapes: &[Shape], area: RectF, x: f32, y: f32) -> Option<(RectF, f32)> {
    let region = hits.iter().rev().find(|r| r.rect.contains(x, y) && hoverable(r, area))?.rect;
    Some(look(region, shapes))
}

fn look(region: RectF, shapes: &[Shape]) -> (RectF, f32) {
    let size = |r: RectF| r.w * r.h;
    let inside = || shapes.iter().filter(|s| within(s.rect, region));
    let drawn = || inside().filter(|s| size(s.rect) >= COVERS * size(region)).max_by(|a, b| size(a.rect).total_cmp(&size(b.rect)));
    inside().find(|s| s.meant).or_else(drawn).map_or((region, RADIUS.min(region.h / 2.0)), |s| (s.rect, s.radius))
}

fn within(r: RectF, outer: RectF) -> bool {
    const SLACK: f32 = 0.5;
    r.x >= outer.x - SLACK
        && r.y >= outer.y - SLACK
        && r.x + r.w <= outer.x + outer.w + SLACK
        && r.y + r.h <= outer.y + outer.h + SLACK
}

/// Checks Windows' global client-area animation preference.
pub fn animations_on() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut on = windows::core::BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    read.is_err() || on.as_bool()
}

/// Stateful hover-highlight controller tracking pointer coordinates and lit region.
#[derive(Default)]
pub struct Hover {
    pointer: Option<(f32, f32)>,
    lit: Option<(RectF, f32)>,
    shapes: Vec<Shape>,
    area: RectF,
}

impl Hover {
    pub fn pointer(&self) -> Option<(f32, f32)> { self.pointer }
    pub fn set_pointer(&mut self, p: Option<(f32, f32)>) { self.pointer = p; }
    pub fn set_area(&mut self, area: RectF) { self.area = area; }
    pub fn set_shapes(&mut self, shapes: Vec<Shape>) { self.shapes = shapes; }
    pub fn lit(&self) -> Option<(RectF, f32)> { self.lit }

    /// Re-evaluates the hovered target and returns true when the highlighted shape changed.
    pub fn sync(&mut self, hits: &[HitRegion]) -> bool {
        let want = self.pointer.and_then(|(x, y)| target(hits, &self.shapes, self.area, x, y));
        let changed = want != self.lit;
        self.lit = want;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::hit::Action;

    fn region(x: f32, y: f32, w: f32, h: f32, action: Action, drag: bool) -> HitRegion {
        HitRegion { rect: RectF { x, y, w, h }, action, drag }
    }

    const AREA: RectF = RectF { x: 0.0, y: 0.0, w: 500.0, h: 300.0 };

    #[test]
    fn a_button_under_the_pointer_lights_up_and_empty_space_does_not() {
        let hits = [region(10.0, 10.0, 40.0, 30.0, Action::ToggleMute, false)];
        assert_eq!(target(&hits, &[], AREA, 20.0, 20.0), Some((hits[0].rect, RADIUS)));
        assert_eq!(target(&hits, &[], AREA, 200.0, 200.0), None);
    }

    #[test]
    fn the_topmost_region_wins() {
        let hits = [
            region(0.0, 0.0, 200.0, 40.0, Action::ToggleMute, false),
            region(10.0, 5.0, 30.0, 30.0, Action::Update, false),
        ];
        assert_eq!(target(&hits, &[], AREA, 20.0, 20.0), Some((hits[1].rect, RADIUS)));
    }

    #[test]
    fn seek_bars_and_sliders_never_light_up_but_drag_out_rows_do() {
        let bar = [region(10.0, 10.0, 200.0, 12.0, Action::VolumeBar, true)];
        assert_eq!(target(&bar, &[], AREA, 20.0, 15.0), None);
        let row = [region(10.0, 10.0, 200.0, 40.0, Action::Shelf(crate::shelf::panel::ShelfAction::All), true)];
        assert!(target(&row, &[], AREA, 20.0, 20.0).is_some());
    }

    #[test]
    fn huge_regions_stay_plain() {
        let hits = [region(0.0, 0.0, 500.0, 250.0, Action::ToggleMute, false)];
        assert_eq!(target(&hits, &[], AREA, 20.0, 20.0), None);
    }

    #[test]
    fn the_light_takes_the_shape_of_the_button_not_of_its_click_area() {
        let hits = [region(100.0, 0.0, 62.0, 30.0, Action::ToggleMute, false)];
        let pill = Shape { rect: RectF { x: 100.0, y: 4.0, w: 60.0, h: 22.0 }, radius: 11.0, meant: false };
        let dot = Shape { rect: RectF { x: 150.0, y: 6.0, w: 4.0, h: 4.0 }, radius: 2.0, meant: false };
        assert_eq!(target(&hits, &[pill, dot], AREA, 101.0, 1.0), Some((pill.rect, 11.0)));
        let card = Shape { rect: AREA, radius: 16.0, meant: false };
        assert_eq!(target(&hits, &[card, dot], AREA, 101.0, 1.0), Some((hits[0].rect, RADIUS)));
    }

    #[test]
    fn a_place_named_for_the_light_wins_over_what_is_drawn() {
        let hits = [region(0.0, 0.0, 100.0, 40.0, Action::ToggleMute, false)];
        let drawn = Shape { rect: hits[0].rect, radius: 4.0, meant: false };
        let named = Shape { rect: RectF { x: 38.0, y: 8.0, w: 24.0, h: 24.0 }, radius: 12.0, meant: true };
        assert_eq!(target(&hits, &[drawn, named], AREA, 5.0, 5.0), Some((named.rect, 12.0)));
    }

    #[test]
    fn it_changes_only_when_the_lit_place_does() {
        let mut h = Hover::default();
        h.set_area(AREA);
        let hits = [region(10.0, 10.0, 40.0, 30.0, Action::ToggleMute, false)];
        h.set_pointer(Some((20.0, 20.0)));
        assert!(h.sync(&hits));
        assert!(!h.sync(&hits));
        h.set_pointer(Some((30.0, 25.0)));
        assert!(!h.sync(&hits));
        h.set_pointer(None);
        assert!(h.sync(&hits) && h.lit().is_none());
    }
}
