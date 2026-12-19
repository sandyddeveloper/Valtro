//! Core Audio endpoint volume & mic-mute watcher with voice-ducking suppression.

use std::sync::Mutex;
use std::sync::atomic::{AtomicI8, Ordering};

use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{PCWSTR, Result, implement};

use crate::events::{AppEvent, EventSender};
use crate::log;

#[derive(Default)]
pub(crate) struct DuckTrack {
    last: Option<(f32, bool)>,
    ducked_from: Option<(f32, bool)>,
}

impl DuckTrack {
    pub(crate) fn should_popup(&mut self, level: f32, muted: bool, chord_down: bool, chord_recent: bool, vol_key: bool) -> bool {
        let prev = self.last.replace((level, muted));
        if vol_key {
            self.ducked_from = None;
            return true;
        }
        if chord_down {
            if self.ducked_from.is_none() {
                self.ducked_from = prev;
            }
            return false;
        }
        if let Some((orig_level, orig_muted)) = self.ducked_from {
            let restored = (level - orig_level).abs() <= 0.02 && muted == orig_muted;
            if restored || chord_recent {
                if restored {
                    self.ducked_from = None;
                }
                return false;
            }
            self.ducked_from = None;
        } else if chord_recent {
            return false;
        }
        true
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback {
    tx: EventSender,
    capture: bool,
    last_muted: AtomicI8,
    duck: Mutex<DuckTrack>,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let Some(d) = (unsafe { data.as_ref() }) else { return Ok(()) };
        let muted = d.bMuted.as_bool();
        if self.capture {
            let prev = self.last_muted.swap(muted as i8, Ordering::Relaxed);
            if prev != muted as i8 {
                self.tx.send(AppEvent::MicMuted(muted));
            }
        } else {
            let popup = self.duck.lock().map_or(true, |mut t| {
                t.should_popup(
                    d.fMasterVolume,
                    muted,
                    super::super::volume_keys::ctrl_win_down(),
                    super::super::volume_keys::voice_chord_recent(),
                    super::super::volume_keys::recent_volume_key(),
                )
            });
            self.tx.send(AppEvent::Volume { level: d.fMasterVolume, muted, popup });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceCallback {
    tx: EventSender,
}

impl IMMNotificationClient_Impl for DeviceCallback_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> { Ok(()) }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, role: ERole, _id: &PCWSTR) -> Result<()> {
        if role == eConsole {
            self.tx.send(AppEvent::AudioDeviceChanged);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &windows::Win32::Foundation::PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

struct Bound {
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Drop for Bound {
    fn drop(&mut self) {
        unsafe { let _ = self.endpoint.UnregisterControlChangeNotify(&self.callback); }
    }
}

/// Watches default render volume and capture mute state, rebinding when default endpoints change.
pub struct AudioWatch {
    tx: EventSender,
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
    render: Option<Bound>,
    capture: Option<Bound>,
}

impl AudioWatch {
    pub fn new(tx: EventSender) -> Result<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IMMNotificationClient = DeviceCallback { tx: tx.clone() }.into();
            enumerator.RegisterEndpointNotificationCallback(&client)?;
            let mut w = AudioWatch { tx, enumerator, client, render: None, capture: None };
            w.rebind();
            Ok(w)
        }
    }

    pub fn rebind(&mut self) {
        self.render = self.bind(eRender, false);
        self.capture = self.bind(eCapture, true);
    }

    fn bind(&self, flow: EDataFlow, capture: bool) -> Option<Bound> {
        unsafe {
            let device = self.enumerator.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            let muted = endpoint.GetMute().map(|m| m.as_bool() as i8).unwrap_or(-1);
            let init_last = endpoint.GetMasterVolumeLevelScalar().ok().map(|l| (l, muted == 1));
            let callback: IAudioEndpointVolumeCallback = VolumeCallback {
                tx: self.tx.clone(),
                capture,
                last_muted: AtomicI8::new(muted),
                duck: Mutex::new(DuckTrack { last: init_last, ducked_from: None }),
            }
            .into();
            if let Err(e) = endpoint.RegisterControlChangeNotify(&callback) {
                log::debug(&format!("volume notify failed: {e}"));
                return None;
            }
            Some(Bound { endpoint, callback })
        }
    }
}

impl Drop for AudioWatch {
    fn drop(&mut self) {
        self.render = None;
        self.capture = None;
        unsafe { let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.client); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ducking_while_voice_chord_is_held_suppresses_popup_and_its_restore() {
        let mut d = DuckTrack { last: Some((0.60, false)), ducked_from: None };
        assert!(!d.should_popup(0.15, false, true, true, false));
        assert!(!d.should_popup(0.60, false, false, false, false));
        assert!(d.should_popup(0.70, false, false, false, false));
        assert!(d.should_popup(0.72, false, true, true, true));
    }
}
