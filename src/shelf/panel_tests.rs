use super::Item;
use super::panel::ShelfPanel;
use super::render::HEAD;
use crate::config::Rgba;
use crate::kept;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::ui::painter::{Painter, shot};

#[test]
fn what_is_dropped_is_there_again_next_time() {
    let file = kept::test_file("shelf");
    let mut s = ShelfPanel::new();
    s.load(file.clone());
    assert!(!s.moves, "files are only moved once that was chosen");
    s.moves = true;
    s.take(&["D:/a.txt".into(), "D:/b".into()]);
    let mut again = ShelfPanel::new();
    again.load(file.clone());
    assert_eq!(again.items, s.items);
    assert_eq!((again.items.len(), again.moves), (2, true));
    std::fs::remove_file(file).unwrap();
}

#[test]
fn where_it_is_dropped_says_what_for() {
    let mut s = ShelfPanel { area: RectF { x: 0.0, y: 40.0, w: 500.0, h: 200.0 }, ..ShelfPanel::default() };
    s.on_hover(450.0, 100.0);
    assert!(s.for_tools(true) && !s.for_tools(false));
    s.on_hover(100.0, 100.0);
    assert!(!s.for_tools(true));
}

#[test]
fn copy_and_move_light_up_in_the_shape_of_the_chosen_one() {
    let area = RectF { x: 0.0, y: 0.0, w: 500.0, h: 200.0 };
    shot::take("shelf-light", 500, 200, |p| {
        for moves in [false, true] {
            let s = ShelfPanel { moves, ..ShelfPanel::default() };
            let mut hits = Vec::new();
            p.keep_shapes();
            s.draw_switch(p, RectF { h: HEAD, ..area }, &mut hits);
            let shapes = p.take_shapes();
            for h in &hits {
                let (x, y) = (h.rect.x + h.rect.w / 2.0, h.rect.y + h.rect.h / 2.0);
                let light = crate::ui::hover::target(&hits, &shapes, area, x, y);
                assert_eq!(light, Some((h.rect.inset(2.0), HEAD / 2.0 - 2.0)), "{:?}", h.action);
            }
        }
    });
}

fn filled(p: &mut Painter) -> ShelfPanel {
    let mut s = ShelfPanel::new();
    let names = ["Holiday photo.jpg", "Report 2026.docx", "Budget.xlsx", "Song.mp3", "Sunset.png", "Trip plan.pdf", "Project", "A very long name of a file.txt"];
    s.items = names.iter().map(|n| Item { path: format!("D:/{n}"), out: false }).collect();
    let looks = [
        (1, '\u{E8A5}', Rgba(0x2B, 0x7C, 0xD3, 0xFF)),
        (2, '\u{E80A}', Rgba(0x21, 0x8C, 0x5A, 0xFF)),
        (3, '\u{E8D6}', Rgba(0xE0, 0x5A, 0x8A, 0xFF)),
        (5, '\u{EA90}', Rgba(0xD2, 0x3B, 0x3B, 0xFF)),
        (6, '\u{E8B7}', Rgba(0xE8, 0xA8, 0x38, 0xFF)),
        (7, '\u{E8A5}', Rgba(0x6C, 0x74, 0x80, 0xFF)),
    ];
    for (i, glyph, c) in looks {
        let icon = shot::app_icon(p, 88, glyph, c);
        s.pictures.insert(s.items[i].path.clone(), icon);
    }
    for (i, kind) in [(0, 1), (4, 3)] {
        let photo = shot::landscape(p, 112, 76, kind);
        s.pictures.insert(s.items[i].path.clone(), photo);
    }
    s
}

#[test]
#[ignore = "a picture for the README"]
fn picture_shelf() {
    shot::tab(PanelId::Shelf, |p, area, hits| filled(p).draw(p, area, hits));
}

#[test]
#[ignore = "for scripts/film.py"]
fn film_shelf() {
    let mut over = ShelfPanel { dragged: Some(true), at: (150.0, 130.0), ..ShelfPanel::default() };
    shot::tab_as("film-shelf-000", PanelId::Shelf, |p, area, hits| over.draw(p, area, hits));
    shot::tab_as("film-shelf-001", PanelId::Shelf, |p, area, hits| {
        let mut s = filled(p);
        s.items.truncate(1);
        s.draw(p, area, hits);
    });
}

#[test]
#[ignore = "pictures to look at"]
fn look_shelf() {
    let small = std::env::var("NP_WIDTH").is_ok_and(|w| w == "520");
    let mut s = ShelfPanel { dragged: (!small).then_some(true), at: (450.0, 100.0), ..ShelfPanel::default() };
    shot::tab(PanelId::Shelf, |p, area, hits| s.draw(p, area, hits));
}
