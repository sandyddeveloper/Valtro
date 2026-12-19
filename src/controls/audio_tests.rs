use super::*;

fn session(key: &str, name: &str, level: f32) -> Session {
    Session { key: key.into(), name: name.into(), level, muted: false }
}

#[test]
fn an_apps_sessions_share_one_row_and_rows_go_by_name() {
    let rows = app_rows(vec![
        session("c:\\b.exe", "Beta", 0.5),
        session("c:\\a.exe", "Alpha", 0.2),
        session("C:\\B.EXE", "Beta", 0.9),
    ]);
    let got: Vec<(&str, f32)> = rows.iter().map(|r| (r.name.as_str(), r.level)).collect();
    assert_eq!(got, [("Alpha", 0.2), ("Beta", 0.9)], "the loudest session stands for the app");
    assert_eq!(rows[1].key, "c:\\b.exe");
}

/// Live check on this PC (run with --ignored): a count only, never names.
#[test]
#[ignore]
fn live_apps_playing_sound_are_read() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let apps = Audio::new().expect("audio").apps();
    let named = apps.iter().filter(|a| !a.name.is_empty()).count();
    println!("apps with sound sessions: {}, named: {named}", apps.len());
    assert_eq!(named, apps.len());
}

#[test]
fn the_microphone_for_calls_is_muted_only_when_it_is_another_device() {
    assert!(!calls_mic_is_other(Some("mic"), Some("mic")), "same device: one mute, as before");
    assert!(calls_mic_is_other(Some("mic"), Some("headset")));
    assert!(!calls_mic_is_other(Some("mic"), None), "no microphone for calls: the default one alone");
    assert!(calls_mic_is_other(None, Some("headset")), "an unreadable id: muting twice does no harm");
}

/// Live check on this PC (run with --ignored, a headset connected as the
/// microphone for calls, no call going on). Both mutes are put back,
/// even when it fails; no device names are printed.
#[test]
#[ignore]
fn live_muting_the_mic_also_mutes_the_one_for_calls() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let audio = Audio::new().expect("audio");
    let device = |role| unsafe { audio.enumerator.GetDefaultAudioEndpoint(eCapture, role) }.expect("a microphone");
    let (main, calls) = (device(eConsole), device(eCommunications));
    assert!(
        device_id(&main) != device_id(&calls),
        "not a valid check: the default microphone is also the one for calls; connect a headset and make it the default for calls"
    );
    let volume = |d: &IMMDevice| -> IAudioEndpointVolume { unsafe { d.Activate(CLSCTX_ALL, None) }.expect("its volume") };
    let (main, calls) = (volume(&main), volume(&calls));
    let muted = |e: &IAudioEndpointVolume| unsafe { e.GetMute() }.expect("mute").as_bool();

    struct PutBack(Vec<(IAudioEndpointVolume, bool)>);
    impl Drop for PutBack {
        fn drop(&mut self) {
            for (e, m) in &self.0 {
                let _ = unsafe { e.SetMute(*m, std::ptr::null()) };
            }
        }
    }
    let _put_back = PutBack(vec![(main.clone(), muted(&main)), (calls.clone(), muted(&calls))]);

    // A Bluetooth headset takes its mute a moment later: wait up to 2 s.
    let settle = |want: bool| {
        let read = || (muted(&main), muted(&calls));
        for _ in 0..40 {
            if read() == (want, want) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        read()
    };
    audio.set_mic_mute(true).expect("mute");
    let after_mute = settle(true);
    audio.set_mic_mute(false).expect("unmute");
    let after_unmute = settle(false);
    println!("(default, for calls) muted after mute: {after_mute:?}, after unmute: {after_unmute:?}");
    assert_eq!(after_mute, (true, true), "muting reaches both microphones");
    assert_eq!(after_unmute, (false, false), "unmuting too");
}

#[test]
fn the_slider_at_zero_mutes_and_above_zero_unmutes() {
    // #83: at 0% Windows still lets a faint sound through unless muted.
    assert_eq!(mute_for_level(0.0, false), Some(true));
    assert_eq!(mute_for_level(0.0, true), None, "already muted");
    assert_eq!(mute_for_level(0.3, true), Some(false));
    assert_eq!(mute_for_level(0.3, false), None);
    assert_eq!(mute_for_level(-0.1, false), Some(true), "clamped to 0");
}
