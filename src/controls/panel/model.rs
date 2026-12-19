//! Quick Controls state model: action dispatch types, tile definitions, and slider coalescing helpers.

use super::super::access::AccessItem;
use super::super::bluetooth;
use super::super::project::ProjectMode;
use super::super::service::{ControlAction, ControlsState, DetailKind};

pub const TILES_PER_PAGE: usize = 6;
/// Slider updates go out at most this often while dragging (~30 Hz).
const SEND_EVERY_MS: u64 = 33;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slider {
    Volume,
    Brightness,
    /// The level of the app in that row of the apps list.
    App(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileId {
    Wifi,
    Bluetooth,
    Airplane,
    Accessibility,
    EnergySaver,
    LiveCaptions,
    NightLight,
    Hotspot,
    Nearby,
    Cast,
    Project,
    Mic,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CtlAction {
    /// A slider's region; dragging it reports `Slide`.
    Slider(Slider),
    /// Dragged to a fraction; `true` when released.
    Slide(Slider, f32, bool),
    SpeakerMute,
    /// The brightness card's screen chip: the next screen.
    SwitchScreen,
    ShowOutputs,
    PickOutput(usize),
    /// Opens or closes the list of apps with their own levels.
    ShowApps,
    /// Mutes or unmutes one app in the per-app volume list.
    AppMute(usize),
    /// The tile's switch.
    Toggle(TileId),
    /// The tile's › part, or a tile that opens something.
    More(TileId),
    Page(usize),
    Settings,
    /// Back from an in-island page to the tiles.
    Back,
    Rescan,
    /// The page's "More … settings" link.
    MoreSettings,
    /// The button under an empty page's text (see `detail_help`).
    Help,
    WifiRow(usize),
    BtRow(usize),
    AccessRow(AccessItem),
    ProjectRow(ProjectMode),
    CastRow,
}

/// How a tile looks: on (accent), off, or not on this PC (greyed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileState {
    On,
    Off,
    Missing,
}

/// What clicking a tile does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TileKind {
    /// The whole tile switches.
    Switch,
    /// Left part switches, › opens more (Wi-Fi, Bluetooth).
    Split,
    /// Opens something; `true` draws a ›.
    Open(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileSpec {
    pub id: TileId,
    pub glyph: char,
    pub label: String,
    pub state: TileState,
    pub kind: TileKind,
}

pub(super) fn detail_kind_of(id: TileId) -> Option<DetailKind> {
    Some(match id {
        TileId::Wifi => DetailKind::Wifi,
        TileId::Bluetooth => DetailKind::Bluetooth,
        TileId::Accessibility => DetailKind::Accessibility,
        TileId::Project => DetailKind::Project,
        TileId::Cast => DetailKind::Cast,
        _ => return None,
    })
}

/// Whether a slider value goes out now: always on release, otherwise at
/// most every `SEND_EVERY_MS`.
pub fn should_send(last: Option<u64>, now: u64, done: bool) -> bool {
    done || last.is_none_or(|t| now.saturating_sub(t) >= SEND_EVERY_MS)
}

/// A fresh state from the service, keeping the value under the pointer so a
/// slider being dragged doesn't jump back.
pub fn merged(mut incoming: ControlsState, dragging: Option<(Slider, f32)>) -> ControlsState {
    match dragging {
        Some((Slider::Volume, v)) => incoming.volume = incoming.volume.map(|(_, m)| (v, m)),
        Some((Slider::Brightness, v)) => incoming.brightness = incoming.brightness.map(|_| v),
        Some((Slider::App(i), v)) => {
            if let Some(a) = incoming.apps.get_mut(i) {
                a.level = v;
            }
        }
        None => {}
    }
    incoming
}

fn switch(v: Option<bool>) -> TileState {
    match v {
        Some(true) => TileState::On,
        Some(false) => TileState::Off,
        None => TileState::Missing,
    }
}

/// The tiles in Windows' order (Microphone last), as the state shows them.
pub fn tiles(st: &ControlsState) -> Vec<TileSpec> {
    use crate::i18n::tr;
    let t = |id, glyph, label: &str, state, kind| TileSpec { id, glyph, label: label.to_string(), state, kind };
    let wifi_label = st.wifi_name.as_deref().filter(|_| st.wifi == Some(true)).unwrap_or(tr("Wi-Fi"));
    let mic = match st.mic_muted {
        Some(m) => switch(Some(!m)),
        None => TileState::Missing,
    };
    vec![
        t(TileId::Wifi, '\u{E701}', wifi_label, switch(st.wifi), TileKind::Split),
        t(TileId::Bluetooth, '\u{E702}', &bluetooth::tile_label(st.bluetooth, st.bt_connected.as_ref(), tr("Bluetooth")), switch(st.bluetooth), TileKind::Split),
        t(TileId::Airplane, '\u{E709}', tr("Airplane mode"), switch(st.airplane), TileKind::Switch),
        t(TileId::Accessibility, '\u{E776}', tr("Accessibility"), TileState::Off, TileKind::Open(true)),
        t(TileId::EnergySaver, '\u{EC0A}', tr("Energy saver"), switch(st.energy_saver), TileKind::Switch),
        t(TileId::LiveCaptions, '\u{ED1E}', tr("Live captions"), switch(Some(st.live_captions)), TileKind::Switch),
        t(TileId::NightLight, '\u{E708}', tr("Night light"), switch(st.night_light), TileKind::Switch),
        t(TileId::Hotspot, '\u{E704}', tr("Mobile hotspot"), switch(st.hotspot), TileKind::Switch),
        t(TileId::Nearby, '\u{E72D}', tr("Nearby sharing"), switch(st.nearby), TileKind::Switch),
        t(TileId::Cast, '\u{EC15}', tr("Cast"), TileState::Off, TileKind::Open(true)),
        t(TileId::Project, '\u{EBC6}', tr("Project"), TileState::Off, TileKind::Open(true)),
        t(TileId::Mic, if st.mic_muted == Some(true) { '\u{EC54}' } else { '\u{E720}' }, tr("Microphone"), mic, TileKind::Switch),
    ]
}

/// What this PC doesn't have goes to the end; the rest keeps its order.
pub(super) fn present_first(mut all: Vec<TileSpec>) -> Vec<TileSpec> {
    all.sort_by_key(|t| t.state == TileState::Missing);
    all
}

/// The service call for flipping a tile, and the new value to show.
pub(super) fn flip(st: &mut ControlsState, id: TileId) -> Option<ControlAction> {
    fn toggle(v: &mut Option<bool>) -> Option<bool> {
        let on = !(*v)?;
        *v = Some(on);
        Some(on)
    }
    Some(match id {
        TileId::Wifi => ControlAction::Wifi(toggle(&mut st.wifi)?),
        TileId::Bluetooth => ControlAction::Bluetooth(toggle(&mut st.bluetooth)?),
        TileId::Airplane => ControlAction::Airplane(toggle(&mut st.airplane)?),
        TileId::NightLight => ControlAction::NightLight(toggle(&mut st.night_light)?),
        TileId::Hotspot => ControlAction::Hotspot(toggle(&mut st.hotspot)?),
        TileId::Nearby => ControlAction::Nearby(toggle(&mut st.nearby)?),
        TileId::EnergySaver => ControlAction::EnergySaver(toggle(&mut st.energy_saver)?),
        TileId::Mic => ControlAction::MicMute(toggle(&mut st.mic_muted)?),
        TileId::LiveCaptions => {
            st.live_captions = !st.live_captions;
            ControlAction::LiveCaptions(st.live_captions)
        }
        TileId::Accessibility | TileId::Cast | TileId::Project => return None,
    })
}

pub(super) fn pages(n: usize) -> usize {
    n.div_ceil(TILES_PER_PAGE).max(1)
}
