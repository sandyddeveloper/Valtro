use std::path::PathBuf;
use std::sync::Arc;

use super::render::{called, made_text, rest_text};
use super::*;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn running() -> ToolsPanel {
    let work = Work::Running {
        job: 4,
        to: To::Mp3,
        part: 0.0,
        kind: Kind::Sound,
        files: s(&["D:\\a.wav"]),
        stop: Arc::default(),
    };
    ToolsPanel { work, ..ToolsPanel::new() }
}

#[test]
fn files_are_taken_in_only_when_they_can_be_converted() {
    let mut t = ToolsPanel::new();
    t.take_files(&s(&["D:\\a.zip"]));
    assert!(matches!(t.work, Work::Empty) && t.trouble.is_some());
    t.take_files(&s(&["D:\\a.png", "D:\\b.png"]));
    assert!(matches!(&t.work, Work::Ready { kind: Kind::Picture, files } if files.len() == 2) && t.trouble.is_none());
    // A running job isn't lost to a new drop.
    let mut t = running();
    t.take_files(&s(&["D:\\b.png"]));
    assert!(matches!(t.work, Work::Running { .. }));
}

#[test]
fn a_finished_job_shows_its_file_and_an_old_one_changes_nothing() {
    let mut t = running();
    assert!(!t.on_progress(3, 0.9) && t.on_progress(4, 0.5));
    assert!(!t.on_converted(3, &Outcome { made: s(&["D:\\x.mp3"]), ..Default::default() }));
    assert!(t.on_converted(4, &Outcome { made: s(&["D:\\a.mp3"]), ..Default::default() }));
    assert!(matches!(&t.work, Work::Done(o) if made_text(&o.made) == "Saved as a.mp3"));
    assert_eq!(t.popups.len(), 1);
}

#[test]
fn after_a_failure_the_files_are_still_there() {
    let mut t = running();
    t.on_converted(4, &Outcome { failed: s(&["D:\\a.wav"]), why: "no support".into(), ..Default::default() });
    assert!(matches!(t.work, Work::Ready { .. }) && t.trouble.as_deref() == Some("no support"));
    // Stopped by hand: nothing to say.
    let mut t = running();
    t.on_converted(4, &Outcome { stopped: true, ..Default::default() });
    assert!(matches!(t.work, Work::Ready { .. }) && t.trouble.is_none() && t.popups.is_empty());
}

#[test]
fn several_files_are_counted() {
    assert_eq!(called(Kind::Picture, &s(&["D:\\a.png"])), "a.png");
    assert_eq!(called(Kind::Video, &s(&["a.mp4", "b.mp4"])), "2 videos");
    assert_eq!(made_text(&s(&["a", "b", "c"])), "3 files saved");
    let o = |failed: &[&str], stopped| rest_text(&Outcome { made: s(&["a"]), failed: s(failed), stopped, ..Default::default() });
    assert_eq!(o(&["D:\\x.png", "D:\\y.png"], false), "Not converted: x.png and 1 more");
    assert!(o(&[], true).starts_with("Stopped"));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_tools() {
    let mut t = ToolsPanel { key: "Ctrl+Print Screen".into(), engine: Some(Engine::Office), ..ToolsPanel::new() };
    t.work = Work::Ready { kind: Kind::Document, files: s(&["D:\\Trip\\Holiday plan.docx"]) };
    use crate::ui::painter::shot;
    shot::tab(PanelId::Tools, |p, area, hits| {
        t.shots = (1..3).map(|i| (PathBuf::from(format!("{i}.png")), shot::landscape(p, 320, 180, i), (1920, 1080))).collect();
        t.draw(p, area, hits);
    });
}
