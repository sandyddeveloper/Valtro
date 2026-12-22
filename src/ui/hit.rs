//! Interactive hit-region dispatch model and drag-action mapping.

use crate::layout::RectF;
use crate::panels::PanelId;

/// User actions emitted by interactive regions drawn inside the island.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SelectTab(PanelId),
    ToggleMore,
    SelectMore(PanelId),
    Update,
    Music(crate::music::MusicAction),
    SeekPreview(f32),
    Task(crate::task_manager::panel::TaskAction),
    Clip(crate::clipboard::panel::ClipAction),
    Notif(crate::notifications::panel::NotifAction),
    Phone(crate::phone::panel::PhoneAction),
    Ctl(crate::controls::panel::CtlAction),
    Cal(crate::calendar::panel::CalAction),
    Todo(crate::todo::panel::TodoAction),
    Note(crate::notes::panel::NoteAction),
    Widget(crate::widgets::panel::WidgetAction),
    Ambient(crate::widgets::ambient_card::AmbientAction),
    Vitals(crate::vitals::actions::VitalsAction),
    Net(crate::network::panel::NetAction),
    Markets(crate::network::markets_panel::MarketAction),
    Dev(crate::dev::panel::DevAction),
    BtGrid(crate::controls::bt_panel::BtGridAction),
    Eye(crate::widgets::eyecare::EyeAction),
    DownloadOpen(String),
    DownloadDismiss,
    Wall(crate::wallpaper::panel::WallAction),
    Search(crate::search::panel::SearchAction),
    Tool(crate::tools::panel::ToolAction),
    Shelf(crate::shelf::panel::ShelfAction),
    Time(crate::screentime::panel::TimeAction),
    Ai(usize),
    AiPrompt(crate::ai::prompts::PromptAction),
    Listen(usize),
    VolumeBar,
    SetVolume(f32),
    ToggleMute,
    QuickMicMute,
    MeetingCycleOutput,
    StopAlarm,
}

/// Interactive DIP bounding box recorded during panel rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct HitRegion {
    pub rect: RectF,
    pub action: Action,
    pub drag: bool,
}

/// Maps a drag fraction `f` (`0..=1`) along a slider/seek region to its live or final action.
pub fn drag_action(base: &Action, f: f32, done: bool) -> Action {
    use crate::controls::panel::CtlAction;
    use crate::vitals::actions::VitalsAction;
    match base {
        Action::VolumeBar => Action::SetVolume(f),
        Action::Ctl(CtlAction::Slider(s)) => Action::Ctl(CtlAction::Slide(*s, f, done)),
        Action::Vitals(VitalsAction::FanSlider) => Action::Vitals(VitalsAction::SlideFan(f, done)),
        Action::Ambient(crate::widgets::ambient_card::AmbientAction::SetLayer(i, _)) => {
            Action::Ambient(crate::widgets::ambient_card::AmbientAction::SetLayer(*i, (f.clamp(0.0, 1.0) * 100.0).round() as u8))
        }
        _ if done => Action::Music(crate::music::MusicAction::Seek(f)),
        _ => Action::SeekPreview(f),
    }
}

/// Converts a drag-capable item region into a file/clipboard drag-out action.
pub fn drag_out(a: &Action) -> Option<Action> {
    use crate::clipboard::panel::ClipAction;
    use crate::shelf::panel::ShelfAction;
    match a {
        Action::Clip(ClipAction::Copy(id)) => Some(Action::Clip(ClipAction::DragStart(*id))),
        Action::Shelf(ShelfAction::Show(path)) => Some(Action::Shelf(ShelfAction::Drag(path.clone()))),
        Action::Shelf(ShelfAction::All) => Some(Action::Shelf(ShelfAction::DragAll)),
        _ => None,
    }
}

/// Returns the topmost (last-drawn) hit region containing `(x, y)`.
pub fn hit_test(regions: &[HitRegion], x: f32, y: f32) -> Option<&HitRegion> {
    regions.iter().rev().find(|r| r.rect.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_the_music_volume_bar_sets_the_volume_not_a_seek() {
        assert_eq!(drag_action(&Action::VolumeBar, 0.4, false), Action::SetVolume(0.4));
        assert_eq!(drag_action(&Action::VolumeBar, 0.7, true), Action::SetVolume(0.7));
    }

    fn region(x: f32, id: PanelId) -> HitRegion {
        HitRegion { rect: RectF { x, y: 0.0, w: 10.0, h: 10.0 }, action: Action::SelectTab(id), drag: false }
    }

    #[test]
    fn hit_test_last_drawn_wins_and_misses_return_none() {
        let regions = [region(0.0, PanelId::Music), region(5.0, PanelId::Clipboard)];
        assert_eq!(hit_test(&regions, 7.0, 5.0).unwrap().action, Action::SelectTab(PanelId::Clipboard));
        assert_eq!(hit_test(&regions, 2.0, 5.0).unwrap().action, Action::SelectTab(PanelId::Music));
        assert!(hit_test(&regions, 50.0, 5.0).is_none());
    }

    #[test]
    fn dragging_a_control_slider_reports_that_slider_not_a_seek() {
        use crate::controls::panel::{CtlAction, Slider};
        let vol = Action::Ctl(CtlAction::Slider(Slider::Volume));
        assert_eq!(drag_action(&vol, 0.4, false), Action::Ctl(CtlAction::Slide(Slider::Volume, 0.4, false)));
        assert_eq!(drag_action(&vol, 0.7, true), Action::Ctl(CtlAction::Slide(Slider::Volume, 0.7, true)));
        let seek = Action::Music(crate::music::MusicAction::Seek(0.0));
        assert_eq!(drag_action(&seek, 0.3, false), Action::SeekPreview(0.3));
        assert_eq!(drag_action(&seek, 0.3, true), Action::Music(crate::music::MusicAction::Seek(0.3)));
    }
}
