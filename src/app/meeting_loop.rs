//! Smart Meeting Assistant lifecycle: detects active Zoom/Meet/Teams/Discord/Slack
//! calls, tracks duration, auto-pauses playing media & Focus popups, and renders
//! compact closed-pill call controls (Mute Mic, Switch Output, live duration).

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_MEDIA_PLAY_PAUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::config::Theme;
use crate::controls::meeting::{
    MeetingSnapshot, MeetingWatch, cycle_audio_output, format_duration, should_auto_pause_media,
};
use crate::controls::privacy::PrivacySnapshot;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};

use super::App;
use super::constants::TIMER_MEETING;
use super::pill_live::{CAM_GREEN, MIC_AMBER, MIC_MUTED, draw_mute_chip, faint};

const GLYPH_OUTPUT: char = '\u{E7F5}';

/// Tracks active video/voice calls without polling when no sensor is open.
#[derive(Default)]
pub(super) struct MeetingController {
    watch: MeetingWatch,
    pub snap: Option<MeetingSnapshot>,
    auto_paused_media: bool,
    timer_on: bool,
}

fn send_media_play_pause() {
    let down = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MEDIA_PLAY_PAUSE, ..Default::default() } },
    };
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VK_MEDIA_PLAY_PAUSE, dwFlags: KEYEVENTF_KEYUP, ..Default::default() },
        },
    };
    unsafe {
        let _ = SendInput(&[down, up], size_of::<INPUT>() as i32);
    }
}

pub(super) fn draw_meeting_strip(
    p: &mut Painter,
    snap: &MeetingSnapshot,
    privacy: &PrivacySnapshot,
    theme: &Theme,
    mut right_edge: f32,
    cy: f32,
    hits: &mut Vec<HitRegion>,
) -> f32 {
    // 1. Speaker output switcher button.
    let out_r = RectF { x: right_edge - 20.0, y: cy - 9.0, w: 20.0, h: 18.0 };
    p.round_rect(out_r, 9.0, faint(theme.text, 0x20));
    p.light_as(out_r, 9.0);
    p.icon(GLYPH_OUTPUT, out_r, 10.0, theme.text);
    hits.push(HitRegion { rect: RectF { x: out_r.x - 2.0, y: 0.0, w: out_r.w + 4.0, h: (out_r.y + out_r.h + 8.0).max(30.0) }, action: Action::MeetingCycleOutput, drag: false });
    right_edge = out_r.x - 4.0;

    // 2. 1-tap microphone mute button.
    let mute_r = RectF { x: right_edge - 20.0, y: cy - 9.0, w: 20.0, h: 18.0 };
    draw_mute_chip(p, mute_r, privacy, theme, hits);
    right_edge = mute_r.x - 6.0;

    // 3. Live call duration readout (mono tabular digits).
    let dur = format_duration(snap.duration_sec);
    let dur_st = TextStyle { size: 11.0, weight: 600, color: theme.text, mono: true, ..TextStyle::default() };
    let dw = p.text_width(&dur, &dur_st).ceil() + 4.0;
    let dur_r = RectF { x: right_edge - dw, y: cy - 9.0, w: dw, h: 18.0 };
    p.text(&dur, dur_r, &dur_st);
    right_edge = dur_r.x - 6.0;

    // 4. Camera/mic active indicator dot.
    let dot_c = if snap.cam_on { CAM_GREEN } else if snap.mic_muted { MIC_MUTED } else { MIC_AMBER };
    p.circle(right_edge - 2.0, cy, 4.8, faint(dot_c, 0x38));
    p.circle(right_edge - 2.0, cy, 2.6, dot_c);
    right_edge - 10.0
}

pub(super) fn meeting_reserve(measure: &impl Fn(&str, &TextStyle) -> f32, snap: &MeetingSnapshot) -> f32 {
    let dur = format_duration(snap.duration_sec);
    let st = TextStyle { size: 11.0, weight: 600, mono: true, ..TextStyle::default() };
    // output chip (20+4) + mute chip (20+6) + duration + dot (16)
    66.0 + measure(&dur, &st).ceil() + 4.0
}

impl App {
    pub(super) fn active_meeting(&self) -> Option<&MeetingSnapshot> {
        self.cfg.current.island.privacy_bar.then_some(self.meeting.snap.as_ref()).flatten().filter(|s| s.active)
    }

    pub(super) fn sync_meeting_state(&mut self) {
        let now = Self::now_ms();
        let next = self.meeting.watch.update(&self.privacy, now);
        let entered = self.meeting.watch.entered_call;
        let left = self.meeting.watch.left_call;
        self.meeting.snap = next;

        if entered {
            let playing = self.panels.iter().find_map(|p| p.live()).is_some_and(|l| l.playing);
            if playing && self.meeting.snap.as_ref().is_some_and(should_auto_pause_media) {
                send_media_play_pause();
                self.meeting.auto_paused_media = true;
            }
        } else if left {
            if self.meeting.auto_paused_media {
                send_media_play_pause();
                self.meeting.auto_paused_media = false;
            }
        }

        let want_timer = self.meeting.snap.as_ref().is_some_and(|s| s.active);
        if want_timer != self.meeting.timer_on {
            self.meeting.timer_on = want_timer;
            unsafe {
                if want_timer {
                    SetTimer(Some(self.hwnd()), TIMER_MEETING, 1000, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd()), TIMER_MEETING);
                }
            }
        }
    }

    pub(super) fn on_meeting_timer(&mut self) {
        self.sync_meeting_state();
        if self.size != crate::layout::SizeClass::Expanded {
            self.redraw();
        }
    }

    pub(super) fn cycle_meeting_output(&mut self) {
        if let Some(name) = cycle_audio_output() {
            self.meeting.watch.set_output_name(name.clone());
            if let Some(s) = &mut self.meeting.snap {
                s.output_name = name.clone();
            }
            self.note('\u{E7F5}', crate::i18n::tr("Audio output"), &name);
            self.redraw();
        }
    }
}
