//! Control action execution on the controls worker thread.

use std::time::{Duration, Instant};

use super::devices::Devices;
use super::{ControlAction, LOOK_MS, SWITCH_MS};
use crate::controls::audio::set_default_output;
use crate::controls::radios::{Kind, Radios};
use crate::controls::wifi::NEEDS_PASSWORD;
use crate::controls::{access, bluetooth, network, nightlight, project, radios, system};
use crate::i18n::{tr, trf};
use crate::log;
use crate::support::Support;

pub(super) fn apply(d: &mut Devices, a: &ControlAction) -> Result<(), String> {
    let audio = || d.audio.as_ref().ok_or_else(|| k!("No sound device").to_string());
    let win = |r: windows::core::Result<()>| r.map_err(|e| e.message().to_string());
    match a {
        ControlAction::Volume(v) => win(audio()?.set_volume(*v)),
        ControlAction::AppVolume(key, v) => win(audio()?.set_app_volume(key, *v)),
        ControlAction::AppMute(key, on) => win(audio()?.set_app_mute(key, *on)),
        ControlAction::SpeakerMute(m) => win(audio()?.set_speaker_mute(*m)),
        ControlAction::MicMute(m) => win(audio()?.set_mic_mute(*m)),
        ControlAction::OutputDevice(id) => match set_default_output(id) {
            Support::Available(()) => Ok(()),
            Support::Unsupported(m) => Err(m),
        },
        ControlAction::SwitchScreen => {
            d.display.switch_screen();
            d.brightness = d.display.brightness();
            Ok(())
        }
        ControlAction::Brightness(v) => {
            // Handles go stale over sleep: look again once before giving up.
            if d.display.set_brightness(*v) || (d.display.look_again().is_some() && d.display.set_brightness(*v)) {
                d.brightness = Some(*v);
                Ok(())
            } else {
                Err(k!("Brightness can't be changed on this screen").into())
            }
        }
        ControlAction::Wifi(on) => set_radio(&d.radios, Kind::Wifi, *on),
        ControlAction::Bluetooth(on) => set_radio(&d.radios, Kind::Bluetooth, *on),
        ControlAction::Airplane(on) => {
            win(radios::set_airplane(*on))?;
            until(k!("Airplane mode"), *on, radios::airplane)
        }
        ControlAction::NightLight(on) => nightlight::set(*on),
        ControlAction::Hotspot(on) => network::set_hotspot(*on),
        ControlAction::Nearby(on) => system::set_nearby(*on),
        ControlAction::EnergySaver(on) => set_energy_saver(*on),
        ControlAction::LiveCaptions(on) => {
            system::set_live_captions(*on, &mut d.procs);
            Ok(())
        }
        ControlAction::Open(target) => {
            system::open(target);
            Ok(())
        }
        ControlAction::Keys(keys) => {
            system::send_keys(keys);
            Ok(())
        }
        ControlAction::Detail(kind) => {
            d.detail = *kind;
            // A list still on its way is waited for, not asked for again.
            d.list_error = None;
            d.list_ready = kind.is_some_and(|k| d.known.contains(&k));
            d.list_slow = false;
            d.last_scan = None;
            d.refresh_list(true);
            Ok(())
        }
        ControlAction::Rescan => {
            // One already on its way is the rescan.
            d.refresh_list(true);
            Ok(())
        }
        ControlAction::WifiConnect(net) => {
            let r = d.wifi().ok_or_else(|| k!("No Wi-Fi adapter").to_string())?.connect(net);
            if matches!(&r, Err(e) if e == NEEDS_PASSWORD) {
                system::open("ms-availablenetworks:");
            }
            d.refresh_list(false);
            r
        }
        ControlAction::WifiDisconnect => {
            if let Some(w) = d.wifi() {
                w.disconnect();
            }
            d.refresh_list(false);
            Ok(())
        }
        ControlAction::BtConnect(address, on) => {
            let r = bluetooth::set_connected(address, *on);
            d.refresh_list(false);
            r
        }
        ControlAction::Access(item, on) => {
            let r = access::set(*item, *on, &mut d.procs);
            // Apps take a moment to start or close.
            std::thread::sleep(Duration::from_millis(400));
            d.refresh_list(false);
            r
        }
        ControlAction::Project(m) => {
            let r = project::set(*m);
            d.refresh_list(false);
            r
        }
    }
}

fn set_energy_saver(on: bool) -> Result<(), String> {
    system::set_energy_saver(on)?;
    until(k!("Energy saver"), on, system::energy_saver)
}

fn set_radio(r: &Radios, k: Kind, on: bool) -> Result<(), String> {
    let at = Instant::now();
    r.set(k, on).map_err(|e| e.message().to_string())?;
    log::debug(&format!("{k:?} {on}: Windows took it after {} ms", at.elapsed().as_millis()));
    let (name, state): (_, fn((Option<bool>, Option<bool>)) -> Option<bool>) = match k {
        Kind::Wifi => (k!("Wi-Fi"), |s| s.0),
        Kind::Bluetooth => (k!("Bluetooth"), |s| s.1),
    };
    let done = until(name, on, || state(r.states()));
    log::debug(&format!("{k:?} {on}: {done:?} after {} ms", at.elapsed().as_millis()));
    done
}

/// Windows says yes first and switches a moment later. Asked too early, it
/// still names the old state, and the switch would jump back.
pub(super) fn until(name: &str, on: bool, state: impl Fn() -> Option<bool>) -> Result<(), String> {
    let end = Instant::now() + Duration::from_millis(SWITCH_MS);
    while state() != Some(on) {
        if Instant::now() >= end {
            return Err(if on { trf("Windows didn't turn {} on", &[&tr(name)]) } else { trf("Windows kept {} on", &[&tr(name)]) });
        }
        std::thread::sleep(Duration::from_millis(LOOK_MS));
    }
    Ok(())
}
