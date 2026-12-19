use super::*;

#[test]
fn filter_paths_match_the_device_address() {
    let path = r"\\?\BTHENUM#{0000110b-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002#7&2a1b&0&A1B2C3D4E5F6_C00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\whsbtsnk";
    assert!(address_in_path("a1:b2:c3:d4:e5:f6", path));
    assert!(!address_in_path("00:11:22:33:44:55", path));
    let usb = r"\\?\USB#VID_1234&PID_5678&MI_00#A1B2C3D4E5F6#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\global";
    assert!(!address_in_path("a1:b2:c3:d4:e5:f6", usb));
}

#[test]
fn a_device_address_reads_as_text_that_finds_its_filters() {
    let a = address_text(0xA1B2_C3D4_E5F6);
    assert_eq!(a, "a1:b2:c3:d4:e5:f6");
    let path = r"\\?\BTHENUM#{0000110b-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002#7&2a1b&0&A1B2C3D4E5F6_C00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\whsbtsnk";
    assert!(address_in_path(&a, path));
    assert_eq!(address_text(0x0000_0000_0A0B), "00:00:00:00:0a:0b");
}

#[test]
#[ignore = "reads this PC's Bluetooth"]
fn live_connected_device_battery() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let at = std::time::Instant::now();
    let dev = connected();
    // Yes/no only: names are the user's.
    let battery = dev.as_ref().and_then(|(a, _)| battery_of(a));
    println!("connected: {}, battery known: {}, {} ms", dev.is_some(), battery.is_some(), at.elapsed().as_millis());
}

#[test]
fn the_tile_prefers_connected_headphones_to_a_mouse() {
    let dev = |name: &str, connected, audio| BtDevice { address: String::new(), name: name.into(), connected, audio };
    let list = [dev("Mouse", true, false), dev("Buds", true, true), dev("Speaker", false, true)];
    assert_eq!(pick_connected(&list).map(|d| d.name.as_str()), Some("Buds"));
    assert_eq!(pick_connected(&list[..1]).map(|d| d.name.as_str()), Some("Mouse"));
    assert_eq!(pick_connected(&list[2..]), None);
}

#[test]
fn the_tile_names_the_connected_device_and_its_battery() {
    let buds = ("Buds".to_string(), Some(80));
    assert_eq!(tile_label(Some(true), Some(&buds), "Bluetooth"), "Buds \u{00B7} 80%");
    assert_eq!(tile_label(Some(true), Some(&("Buds".to_string(), None)), "Bluetooth"), "Buds");
    assert_eq!(tile_label(Some(true), None, "Bluetooth"), "Bluetooth");
    assert_eq!(tile_label(Some(false), Some(&buds), "Bluetooth"), "Bluetooth", "off: nothing is connected");
    assert_eq!(tile_label(Some(true), Some(&(String::new(), None)), "Bluetooth"), "Bluetooth");
}

#[test]
fn a_name_ends_at_its_first_nul() {
    let mut raw = [0u16; 248];
    for (i, c) in "Buds".encode_utf16().enumerate() {
        raw[i] = c;
    }
    assert_eq!(name_text(&raw), "Buds");
    assert_eq!(name_text(&[0u16; 4]), "");
}

/// Counts only: the devices' names are the user's.
#[test]
#[ignore = "reads this PC's paired devices"]
fn live_paired_devices_are_listed() {
    let t = std::time::Instant::now();
    let list = devices();
    println!(
        "paired: {}, connected: {}, audio: {}, took {} ms",
        list.len(),
        list.iter().filter(|d| d.connected).count(),
        list.iter().filter(|d| d.audio).count(),
        t.elapsed().as_millis()
    );
    println!("Bluetooth on (Windows' switch): {:?}", super::super::radios::Radios::new().states().1);
}

/// As the app asks: on a thread of its own, from a UI thread, with the
/// "just connected" watcher running. Counts only.
#[test]
#[ignore = "reads this PC's paired devices"]
fn live_paired_devices_are_listed_as_the_app_asks() {
    let _queue = crate::ui_thread().unwrap();
    let (tx, _rx) = crate::events::EventSender::new(windows::Win32::Foundation::HWND::default());
    let _watch = crate::popups::sources::BluetoothWatch::new(tx).unwrap();
    for round in 0..3 {
        let (send, got) = std::sync::mpsc::channel();
        let t = std::time::Instant::now();
        crate::net::spawn("controls-list", move || {
            let _ = send.send(devices().len());
        });
        let n = got.recv_timeout(std::time::Duration::from_secs(20));
        println!("round {round}: {n:?} after {} ms", t.elapsed().as_millis());
    }
}
