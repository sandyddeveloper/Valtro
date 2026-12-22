//! Smart Meeting Assistant: detects active video/voice calls across Zoom,
//! Google Meet, Microsoft Teams, Discord, and Slack Huddle, tracks call
//! duration and transitions, and cycles the default speaker output safely.

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::core::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible};

use super::audio::{Audio, Output, set_default_output};
use super::privacy::PrivacySnapshot;
use crate::support::Support;

/// Live snapshot of an active (or inactive) meeting/call session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeetingSnapshot {
    pub active: bool,
    pub app: String,
    pub started_ms: u64,
    pub duration_sec: u64,
    pub cam_on: bool,
    pub mic_muted: bool,
    pub output_name: String,
}

/// Stateful call tracker emitting start/end transitions and elapsed duration.
#[derive(Clone, Debug, Default)]
pub struct MeetingWatch {
    active: bool,
    app: String,
    started_ms: u64,
    output_name: String,
    pub entered_call: bool,
    pub left_call: bool,
}

impl MeetingWatch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates state from live camera/mic privacy data and current window titles.
    pub fn update(&mut self, privacy: &PrivacySnapshot, now_ms: u64) -> Option<MeetingSnapshot> {
        let titles = if privacy.any_active() { enum_window_titles() } else { Vec::new() };
        self.update_with_titles(privacy, &titles, now_ms)
    }

    /// Testable core transition logic accepting pre-collected window titles.
    pub fn update_with_titles(&mut self, privacy: &PrivacySnapshot, titles: &[String], now_ms: u64) -> Option<MeetingSnapshot> {
        self.entered_call = false;
        self.left_call = false;
        match detect_call(privacy, titles) {
            Some(app) => {
                if !self.active {
                    self.active = true;
                    self.entered_call = true;
                    self.started_ms = now_ms;
                    self.app = app;
                    if self.output_name.is_empty() {
                        self.output_name = current_output_name();
                    }
                } else if self.app != app {
                    self.app = app;
                }
                Some(MeetingSnapshot {
                    active: true,
                    app: self.app.clone(),
                    started_ms: self.started_ms,
                    duration_sec: now_ms.saturating_sub(self.started_ms) / 1000,
                    cam_on: privacy.cam_active(),
                    mic_muted: privacy.mic_muted,
                    output_name: self.output_name.clone(),
                })
            }
            None => {
                if self.active {
                    self.active = false;
                    self.left_call = true;
                    self.app.clear();
                    self.started_ms = 0;
                    self.output_name.clear();
                }
                None
            }
        }
    }

    /// Updates the cached output device name immediately after switching speakers.
    pub fn set_output_name(&mut self, name: String) {
        self.output_name = name;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}

/// Identifies an active meeting app by combining ConsentStore camera/mic usage
/// with visible window titles (never triggers while camera and mic are both idle).
pub fn detect_call(privacy: &PrivacySnapshot, titles: &[String]) -> Option<String> {
    if !privacy.any_active() {
        return None;
    }
    let sensors: Vec<String> = privacy.cam_apps.iter().chain(&privacy.mic_apps).map(|s| s.to_ascii_lowercase()).collect();
    for app in &sensors {
        if let Some(name) = direct_sensor_app(app) {
            return Some(name.into());
        }
        if app == "slack" && titles.iter().any(|t| t.to_ascii_lowercase().contains("huddle")) {
            return Some("Slack Huddle".into());
        }
    }
    titles.iter().find_map(|t| app_from_title(t).map(str::to_string))
}

fn direct_sensor_app(lower: &str) -> Option<&'static str> {
    match lower {
        "zoom" => Some("Zoom"),
        "teams" | "ms-teams" | "msteams" => Some("Microsoft Teams"),
        "discord" | "discordptb" | "discordcanary" => Some("Discord"),
        _ => None,
    }
}

fn app_from_title(title: &str) -> Option<&'static str> {
    let low = title.to_ascii_lowercase();
    if low.contains("zoom meeting") {
        Some("Zoom")
    } else if low.contains("google meet") || low.contains("meet.google.com") {
        Some("Google Meet")
    } else if low.contains("microsoft teams") {
        Some("Microsoft Teams")
    } else if low.contains("slack") && low.contains("huddle") {
        Some("Slack Huddle")
    } else if low.contains("discord") {
        Some("Discord")
    } else {
        None
    }
}

/// Formats an elapsed duration in seconds as `MM:SS` or `H:MM:SS`.
pub fn format_duration(sec: u64) -> String {
    let (h, m, s) = (sec / 3600, (sec % 3600) / 60, sec % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// Returns true when background media should auto-pause for the meeting snapshot.
pub fn should_auto_pause_media(snap: &MeetingSnapshot) -> bool {
    snap.active
}

/// Reads the friendly name of the current default audio render endpoint.
pub fn current_output_name() -> String {
    Audio::new().ok().and_then(|a| a.list_outputs().into_iter().find(|o| o.default).map(|o| o.name)).unwrap_or_default()
}

pub(crate) fn next_output_index(outputs: &[Output]) -> Option<usize> {
    (outputs.len() >= 2).then(|| (outputs.iter().position(|o| o.default).unwrap_or(0) + 1) % outputs.len())
}

/// Cycles to the next active speaker/headset output device using `IPolicyConfig`.
pub fn cycle_audio_output() -> Option<String> {
    let audio = Audio::new().ok()?;
    let outputs = audio.list_outputs();
    let next = next_output_index(&outputs)?;
    matches!(set_default_output(&outputs[next].id), Support::Available(())).then(|| outputs[next].name.clone())
}

/// Collects titles of all visible top-level windows.
pub fn enum_window_titles() -> Vec<String> {
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp.0 as *mut Vec<String>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            let n = unsafe { GetWindowTextLengthW(hwnd) };
            if n > 0 {
                let mut buf = vec![0u16; n as usize + 1];
                let got = unsafe { GetWindowTextW(hwnd, &mut buf) };
                if got > 0 {
                    let s = String::from_utf16_lossy(&buf[..got as usize]);
                    if !s.trim().is_empty() {
                        out.push(s);
                    }
                }
            }
        }
        BOOL(1)
    }
    let mut titles: Vec<String> = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut titles as *mut Vec<String> as isize)); }
    titles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mic(app: &str) -> PrivacySnapshot {
        PrivacySnapshot { cam_apps: Vec::new(), mic_apps: vec![app.into()], mic_muted: false }
    }

    #[test]
    fn formats_duration_mm_ss_and_h_mm_ss() {
        assert_eq!(format_duration(0), "00:00");
        assert_eq!(format_duration(65), "01:05");
        assert_eq!(format_duration(3599), "59:59");
        assert_eq!(format_duration(3600), "1:00:00");
        assert_eq!(format_duration(3723), "1:02:03");
    }

    #[test]
    fn detects_all_supported_meeting_apps_only_when_sensors_active() {
        let idle = PrivacySnapshot::default();
        assert_eq!(detect_call(&idle, &["Zoom Meeting".into(), "Google Meet".into()]), None);
        assert_eq!(detect_call(&mic("Zoom"), &["Discord - General".into()]).as_deref(), Some("Zoom"));
        assert_eq!(detect_call(&mic("Teams"), &[]).as_deref(), Some("Microsoft Teams"));
        assert_eq!(detect_call(&mic("Discord"), &[]).as_deref(), Some("Discord"));
        assert_eq!(detect_call(&mic("Chrome"), &["Meet - abc - Google Meet".into()]).as_deref(), Some("Google Meet"));
        assert_eq!(detect_call(&mic("Edge"), &["meet.google.com/xyz".into()]).as_deref(), Some("Google Meet"));
        assert_eq!(detect_call(&mic("Chrome"), &["Zoom Meeting".into()]).as_deref(), Some("Zoom"));
        assert_eq!(detect_call(&mic("Chrome"), &["Standup | Microsoft Teams".into()]).as_deref(), Some("Microsoft Teams"));
        assert_eq!(detect_call(&mic("Slack"), &["Slack | Huddle #eng".into()]).as_deref(), Some("Slack Huddle"));
        assert_eq!(detect_call(&mic("Chrome"), &["Slack | #general".into()]), None);
        assert_eq!(detect_call(&mic("Chrome"), &["Slack Huddle - Design".into()]).as_deref(), Some("Slack Huddle"));
    }

    #[test]
    fn watch_tracks_start_duration_and_end_transitions() {
        let mut watch = MeetingWatch::new();
        watch.set_output_name("Headphones".into());
        let idle = PrivacySnapshot::default();
        assert!(watch.update_with_titles(&idle, &[], 1_000).is_none());
        assert!(!watch.entered_call && !watch.left_call);

        let mut cam_mic = mic("Zoom");
        cam_mic.cam_apps.push("Zoom".into());
        let s1 = watch.update_with_titles(&cam_mic, &[], 10_000).expect("call entered");
        assert!(watch.entered_call && !watch.left_call && s1.active && s1.cam_on && !s1.mic_muted);
        assert_eq!(s1.duration_sec, 0);
        assert!(should_auto_pause_media(&s1));

        let mut muted = cam_mic.clone();
        muted.mic_muted = true;
        let s2 = watch.update_with_titles(&muted, &[], 75_500).expect("call ongoing");
        assert!(!watch.entered_call && !watch.left_call && s2.duration_sec == 65);
        assert!(should_auto_pause_media(&s2));

        assert!(watch.update_with_titles(&idle, &[], 80_000).is_none());
        assert!(!watch.entered_call && watch.left_call && !watch.is_active());
    }

    #[test]
    fn next_output_index_wraps_around() {
        let one = vec![Output { id: "1".into(), name: "Speakers".into(), default: true }];
        assert_eq!(next_output_index(&one), None);
        let two = vec![
            Output { id: "1".into(), name: "Speakers".into(), default: false },
            Output { id: "2".into(), name: "Headset".into(), default: true },
        ];
        assert_eq!(next_output_index(&two), Some(0));
    }
}
