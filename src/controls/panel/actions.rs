//! Slider, device picker, detail sub-page, and row action handlers for `ControlsPanel`.

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::super::access::AccessItem;
use super::super::service::{ControlAction, DetailKind};
use super::super::system::KEYS_CAST;
use super::{ControlsPanel, CtlAction, Slider, should_send};

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

impl ControlsPanel {
    pub(super) fn act(&self, a: ControlAction) {
        if let Some(s) = &self.service {
            s.act(a);
        }
    }

    pub(super) fn slide(&mut self, s: Slider, f: f32, done: bool) -> bool {
        let Some(st) = &mut self.state else { return false };
        let action = match s {
            Slider::Volume => match st.volume {
                Some((_, muted)) => {
                    st.volume = Some((f, muted && f <= 0.0));
                    ControlAction::Volume(f)
                }
                None => return false,
            },
            Slider::Brightness if st.brightness.is_none() => return false,
            Slider::Brightness => {
                st.brightness = Some(f);
                ControlAction::Brightness(f)
            }
            Slider::App(i) => {
                let Some(a) = st.apps.get_mut(i) else { return false };
                (a.level, a.muted) = (f, a.muted && f <= 0.0);
                ControlAction::AppVolume(a.key.clone(), f)
            }
        };
        self.dragging = (!done).then_some((s, f));
        let now = tick_ms();
        if should_send(self.last_send, now, done) {
            self.act(action);
            self.last_send = if done { None } else { Some(now) };
        }
        true
    }

    pub(super) fn pick_output(&mut self, i: usize) -> bool {
        self.outputs_open = false;
        let Some(st) = &mut self.state else { return true };
        let Some(id) = st.outputs.get(i).map(|o| o.id.clone()) else { return true };
        for (n, o) in st.outputs.iter_mut().enumerate() {
            o.default = n == i;
        }
        self.act(ControlAction::OutputDevice(id));
        true
    }

    pub(super) fn open_detail(&mut self, kind: DetailKind) -> bool {
        self.detail = Some(kind);
        self.detail_scroll = 0.0;
        self.pending = None;
        self.act(ControlAction::Detail(Some(kind)));
        true
    }

    pub(super) fn close_detail(&mut self) -> bool {
        self.detail = None;
        self.pending = None;
        self.act(ControlAction::Detail(None));
        true
    }

    pub(super) fn toggle_app_mute(&mut self, i: usize) -> bool {
        let Some(st) = &mut self.state else { return false };
        let Some(app) = st.apps.get_mut(i) else { return false };
        app.muted = !app.muted;
        let a = ControlAction::AppMute(app.key.clone(), app.muted);
        self.act(a);
        true
    }

    /// A row click on an in-island page.
    pub(super) fn row_action(&mut self, a: &CtlAction) -> bool {
        let Some(st) = &mut self.state else { return false };
        let out = match a {
            CtlAction::WifiRow(i) => st.networks.get(*i).map(|n| {
                self.pending = Some(n.ssid.clone());
                if n.connected { ControlAction::WifiDisconnect } else { ControlAction::WifiConnect(n.clone()) }
            }),
            CtlAction::BtRow(i) => st.bt_devices.get(*i).filter(|d| d.audio).map(|d| {
                self.pending = Some(d.address.clone());
                ControlAction::BtConnect(d.address.clone(), !d.connected)
            }),
            CtlAction::AccessRow(item) => {
                let a = &mut st.access;
                let slot = match item {
                    AccessItem::Magnifier => &mut a.magnifier,
                    AccessItem::ColorFilters => &mut a.color_filters,
                    AccessItem::Narrator => &mut a.narrator,
                    AccessItem::MonoAudio => &mut a.mono_audio,
                    AccessItem::LiveCaptions => &mut a.live_captions,
                    AccessItem::StickyKeys => &mut a.sticky_keys,
                    AccessItem::VoiceAccess => &mut a.voice_access,
                };
                slot.map(|on| {
                    *slot = Some(!on);
                    ControlAction::Access(*item, !on)
                })
            }
            CtlAction::ProjectRow(m) => {
                st.project = Some(*m);
                Some(ControlAction::Project(*m))
            }
            CtlAction::CastRow => Some(ControlAction::Keys(KEYS_CAST)),
            _ => None,
        };
        match out {
            Some(c) => {
                self.act(c);
                true
            }
            None => false,
        }
    }
}
