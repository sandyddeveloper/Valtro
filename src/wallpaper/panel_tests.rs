use super::Pick;
use super::panel::{WallAction, WallPanel};
use super::render::{GAP, card_rect, max_scroll, visible};
use super::sources::{Picture, SECTIONS, Section};
use super::state::{Changes, FRESH_MS, RETRY_MS, cards, daily_due, stale};
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::ui::hit::Action;

const AREA: RectF = RectF { x: 10.0, y: 40.0, w: 500.0, h: 168.0 };

fn pics(n: usize) -> Vec<Picture> {
    (0..n).map(|i| Picture { id: format!("p{i}"), ..Picture::default() }).collect()
}

#[test]
fn your_own_wallpaper_sits_under_the_newest() {
    let c = cards(&pics(3));
    assert_eq!((&c[0], &c[1], c.len()), (&Pick::Picture("p0".into()), &Pick::Yours, 4));
    assert_eq!(cards(&[]), [Pick::Yours]);
    let (a, b) = (card_rect(0, AREA, 0.0), card_rect(1, AREA, 0.0));
    assert!(a.x == b.x && b.y == a.y + a.h + GAP && b.y + b.h <= AREA.y + AREA.h + 0.01);
}

#[test]
fn scrolling_ends_with_the_last_card_in_full_view() {
    let end = max_scroll(16, AREA);
    let last = card_rect(15, AREA, end);
    assert!((last.x + last.w - AREA.x - AREA.w).abs() < 0.01);
    assert_eq!((max_scroll(2, AREA), max_scroll(0, AREA)), (0.0, 0.0));
}

#[test]
fn of_quick_clicks_the_last_one_wins() {
    let (a, b, c) = (Pick::Picture("a".into()), Pick::Picture("b".into()), Pick::Yours);
    let mut ch = Changes::default();
    assert_eq!(ch.click(&a), Some(a.clone()));
    assert_eq!((ch.click(&b), ch.click(&c)), (None, None));
    assert_eq!(ch.marked(), Some(&c));
    assert_eq!((ch.done(), ch.done()), (Some(c), None));
    // Back to the one being put up: nothing more to do after it.
    ch.click(&a);
    ch.click(&b);
    ch.click(&a);
    assert_eq!((ch.marked().cloned(), ch.done()), (Some(a), None));
}

#[test]
fn half_hidden_cards_take_clicks_only_where_they_show() {
    let r = RectF { x: -50.0, y: 40.0, w: 100.0, h: 80.0 };
    assert_eq!(visible(r, AREA), Some(RectF { x: 10.0, w: 40.0, ..r }));
    assert_eq!(visible(RectF { x: 600.0, ..r }, AREA), None);
}

#[test]
fn a_list_is_looked_up_again_in_time_and_on_a_new_day() {
    assert!(stale(None, 0, 7));
    assert!(!stale(Some((0, 7, true)), FRESH_MS - 1, 7) && stale(Some((0, 7, true)), FRESH_MS, 7));
    assert!(!stale(Some((0, 7, false)), RETRY_MS - 1, 7) && stale(Some((0, 7, false)), RETRY_MS, 7));
    assert!(stale(Some((0, 7, true)), 1, 8));
}

#[test]
fn the_daily_picture_is_due_once_a_day_when_section_keyword_or_quality_changes() {
    use crate::config::WallpaperQuality::{Best8K, Native};
    let last = Some((0, 7, Section::Calm, String::new(), Best8K));
    assert!(daily_due(None, 0, 7, Section::Calm, "", Best8K));
    assert!(!daily_due(last.as_ref(), 1, 7, Section::Calm, "", Best8K));
    assert!(daily_due(last.as_ref(), 1, 8, Section::Calm, "", Best8K));
    assert!(daily_due(last.as_ref(), 1, 7, Section::Space, "", Best8K));
    assert!(daily_due(last.as_ref(), 1, 7, Section::Calm, "avengers", Best8K));
    assert!(daily_due(last.as_ref(), 1, 7, Section::Calm, "", Native));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_wallpapers() {
    use crate::ui::painter::shot;
    let mut w = WallPanel::new();
    w.shelf().pictures = pics(9);
    w.daily = Some(w.section);
    w.current = Some(Pick::Picture("p0".into()));
    shot::tab(PanelId::Wallpapers, |p, area, hits| {
        for (i, pick) in cards(&pics(9)).into_iter().enumerate() {
            let look = shot::landscape(p, 320, 180, i);
            w.thumbs.insert(pick, look);
        }
        w.draw(p, area, hits);
    });
}

#[test]
fn the_sections_stay_clear_of_the_switch_at_any_width() {
    // The narrowest island in Settings, the usual one, a wide one.
    for w in [464.0, 504.0, 528.0, 760.0] {
        let mut hits = Vec::new();
        crate::ui::painter::shot::take(&format!("wall-head-{w}"), w as u32, 28, |p| {
            let theme = p.theme.clone();
            WallPanel::new().draw_head(p, RectF { x: 0.0, y: 0.0, w, h: 28.0 }, &theme, &mut hits);
        });
        let daily = hits.iter().find(|h| h.action == Action::Wall(WallAction::ToggleDaily)).unwrap().rect;
        let sections: Vec<RectF> = hits.iter().filter(|h| matches!(h.action, Action::Wall(WallAction::Section(_)))).map(|h| h.rect).collect();
        assert_eq!(sections.len(), SECTIONS.len());
        assert!(sections.iter().all(|r| r.x + r.w <= daily.x), "{w}: {} > {}", sections.last().unwrap().x + sections.last().unwrap().w, daily.x);
    }
}
