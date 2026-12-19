use super::cards::{CHARGING, CHARGING_ON_LIGHT, GLYPH_BATTERY_0, GLYPH_BATTERY_FULL, GLYPH_CHARGING_0, GLYPH_MUTE, GLYPH_VOLUME};
use super::detail::{detail_empty, detail_help};
use super::model::{detail_kind_of, flip, pages};
use super::tiles::{DOTS_W, LABEL_H, TILE_BTN_MAX_H, tile_cells};
use super::*;
use crate::controls::project::ProjectMode;

pub(super) fn state() -> ControlsState {
    ControlsState {
        volume: Some((0.2, false)),
        mic_muted: Some(false),
        brightness: Some(0.5),
        wifi: Some(true),
        wifi_name: Some("Home".into()),
        bluetooth: Some(false),
        ..ControlsState::default()
    }
}

#[test]
fn quick_tiles_stay_compact_however_tall_the_island_is() {
    // #57: short, wide buttons like Windows' quick settings, centred.
    let tall = RectF { x: 300.0, y: 40.0, w: 330.0, h: 260.0 };
    let cells = tile_cells(tall);
    assert_eq!(cells.len(), TILES_PER_PAGE);
    for c in &cells {
        assert!(c.h - LABEL_H <= TILE_BTN_MAX_H, "button {} tall", c.h - LABEL_H);
        assert!(c.x >= tall.x && c.x + c.w <= tall.x + tall.w - DOTS_W + 0.01);
        assert!(c.y >= tall.y && c.y + c.h <= tall.y + tall.h + 0.01);
    }
    let (top, bottom) = (cells[0].y - tall.y, tall.y + tall.h - (cells[5].y + cells[5].h));
    assert!((top - bottom).abs() < 1.0, "centred: {top} above, {bottom} below");
}

#[test]
fn quick_tiles_shrink_to_fit_a_short_island() {
    let short = RectF { x: 0.0, y: 0.0, w: 300.0, h: 120.0 };
    let cells = tile_cells(short);
    assert!(cells.iter().all(|c| c.y >= 0.0 && c.y + c.h <= 120.0 + 0.01));
    assert!(cells[0].h - LABEL_H > 20.0, "still a button");
}

#[test]
fn a_bluetooth_list_windows_never_gives_offers_its_troubleshooter() {
    let asked = ControlsState { list_ready: false, ..state() };
    assert_eq!(detail_empty(DetailKind::Bluetooth, &asked), "Looking…");
    assert_eq!(detail_help(DetailKind::Bluetooth, &asked), None);
    let slow = ControlsState { list_slow: true, ..asked.clone() };
    assert!(detail_empty(DetailKind::Bluetooth, &slow).starts_with("Windows hasn't found"));
    assert_eq!(detail_help(DetailKind::Bluetooth, &slow), Some(("Troubleshoot", "ms-settings:troubleshoot")));
    // Wi-Fi waits for the location question instead.
    assert_eq!(detail_help(DetailKind::Wifi, &slow), None);
    // A late list replaces it.
    let late = ControlsState { list_ready: true, ..slow };
    assert_eq!(detail_help(DetailKind::Bluetooth, &late), None);
}

#[test]
fn slider_values_go_out_at_most_every_33ms_but_always_on_release() {
    assert!(should_send(None, 1000, false));
    assert!(!should_send(Some(1000), 1020, false));
    assert!(should_send(Some(1000), 1033, false));
    assert!(should_send(Some(1000), 1001, true));
}

#[test]
fn incoming_state_keeps_the_value_being_dragged() {
    let got = merged(state(), Some((Slider::Volume, 0.8)));
    assert_eq!(got.volume, Some((0.8, false)));
    assert_eq!(got.brightness, Some(0.5));
    let got = merged(state(), Some((Slider::Brightness, 0.1)));
    assert_eq!(got.brightness, Some(0.1));
    assert_eq!(merged(state(), None), state());
}

#[test]
fn volume_icon_follows_level_and_mute() {
    assert_eq!(volume_glyph(0.5, true), GLYPH_MUTE);
    assert_eq!(volume_glyph(0.0, false), GLYPH_MUTE);
    assert_eq!(volume_glyph(0.1, false), GLYPH_VOLUME[1]);
    assert_eq!(volume_glyph(1.0, false), GLYPH_VOLUME[3]);
}

#[test]
fn tiles_follow_windows_order_on_two_pages_without_power_mode() {
    let t = tiles(&state());
    let ids: Vec<TileId> = t.iter().map(|t| t.id).collect();
    assert_eq!(
        ids,
        [
            TileId::Wifi,
            TileId::Bluetooth,
            TileId::Airplane,
            TileId::Accessibility,
            TileId::EnergySaver,
            TileId::LiveCaptions,
            TileId::NightLight,
            TileId::Hotspot,
            TileId::Nearby,
            TileId::Cast,
            TileId::Project,
            TileId::Mic,
        ]
    );
    assert_eq!(pages(t.len()), 2);
}

#[test]
fn wifi_tile_shows_the_network_name_only_while_on() {
    assert_eq!(tiles(&state())[0].label, "Home");
    let off = ControlsState { wifi: Some(false), ..state() };
    assert_eq!(tiles(&off)[0].label, "Wi-Fi");
    assert_eq!(tiles(&off)[0].state, TileState::Off);
}

#[test]
fn missing_hardware_is_greyed_and_a_flip_does_nothing() {
    let mut st = state();
    assert_eq!(tiles(&st)[7].state, TileState::Missing);
    assert_eq!(flip(&mut st, TileId::Hotspot), None);
    assert_eq!(flip(&mut st, TileId::Bluetooth), Some(ControlAction::Bluetooth(true)));
    assert_eq!(st.bluetooth, Some(true));
    assert_eq!(flip(&mut st, TileId::Mic), Some(ControlAction::MicMute(true)));
}

#[test]
fn wifi_page_puts_the_connected_network_first_with_disconnect() {
    use super::super::wifi::WifiNet;
    let st = ControlsState {
        networks: vec![
            WifiNet { ssid: "Home".into(), bars: 4, secure: true, connected: true },
            WifiNet { ssid: "Cafe".into(), bars: 2, secure: false, connected: false },
        ],
        ..state()
    };
    let rows = detail_rows(DetailKind::Wifi, &st, Some("Cafe"));
    assert_eq!(rows[0].control, RowControl::Button("Disconnect"));
    assert_eq!(rows[0].sub.as_deref(), Some("Connected, secured"));
    assert!(rows[0].selected);
    assert_eq!(rows[1].control, RowControl::Button("Connect"));
    assert_eq!(rows[1].sub.as_deref(), Some("Working on it…"));
    assert_eq!(rows[1].action, Some(CtlAction::WifiRow(1)));
}

#[test]
fn a_connected_bluetooth_device_shows_its_battery_beside_connected() {
    use super::super::bluetooth::BtDevice;
    let dev = |name: &str, connected| BtDevice { address: name.into(), name: name.into(), connected, audio: true };
    let st = ControlsState { bt_devices: vec![dev("Buds", true), dev("Speaker", false)], bt_connected: Some(("Buds".into(), Some(80))), ..state() };
    let rows = detail_rows(DetailKind::Bluetooth, &st, None);
    assert_eq!(rows[0].sub.as_deref(), Some("Connected \u{00B7} 80%"));
    assert_eq!(rows[1].sub.as_deref(), Some("Paired"));
    // Not known yet: just connected.
    let unknown = ControlsState { bt_connected: Some(("Buds".into(), None)), ..st };
    assert_eq!(detail_rows(DetailKind::Bluetooth, &unknown, None)[0].sub.as_deref(), Some("Connected"));
}

#[test]
fn project_page_lists_four_modes_and_marks_the_current_one() {
    let st = ControlsState { project: Some(ProjectMode::Extend), ..state() };
    let rows = detail_rows(DetailKind::Project, &st, None);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows.iter().filter(|r| r.selected).map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Extend"]);
}

#[test]
fn accessibility_page_has_switches_and_skips_missing_items() {
    let mut st = state();
    st.access.magnifier = Some(true);
    st.access.sticky_keys = Some(false);
    let rows = detail_rows(DetailKind::Accessibility, &st, None);
    let got: Vec<(&str, RowControl)> = rows.iter().map(|r| (r.title.as_str(), r.control.clone())).collect();
    assert_eq!(got, [("Magnifier", RowControl::Switch(true)), ("Sticky keys", RowControl::Switch(false))]);
}

#[test]
fn the_more_arrow_opens_a_page_for_wifi_bluetooth_accessibility_cast_and_project() {
    for id in [TileId::Wifi, TileId::Bluetooth, TileId::Accessibility, TileId::Cast, TileId::Project] {
        assert!(detail_kind_of(id).is_some(), "{id:?}");
    }
    assert_eq!(detail_kind_of(TileId::EnergySaver), None);
}

#[test]
fn energy_saver_is_a_switch_that_flips_in_place_not_a_settings_link() {
    let mut st = ControlsState { energy_saver: Some(false), ..state() };
    assert_eq!(tiles(&st)[4].kind, TileKind::Switch);
    assert_eq!(flip(&mut st, TileId::EnergySaver), Some(ControlAction::EnergySaver(true)));
    assert_eq!(st.energy_saver, Some(true));
}

#[test]
fn battery_icon_tracks_level_and_charging() {
    assert_eq!(battery_glyph(100, false), GLYPH_BATTERY_FULL);
    assert_eq!(battery_glyph(83, true), char::from_u32(GLYPH_CHARGING_0 + 8).unwrap());
    assert_eq!(battery_glyph(4, false), char::from_u32(GLYPH_BATTERY_0).unwrap());
}

#[test]
fn a_charging_battery_is_green_on_every_theme() {
    let cfg = crate::config::Config::default();
    for (name, theme) in &cfg.themes {
        assert_eq!(battery_color(false, theme), theme.text, "{name}");
        let want = if name == "light" { CHARGING_ON_LIGHT } else { CHARGING };
        assert_eq!(battery_color(true, theme), want, "{name}");
    }
}
