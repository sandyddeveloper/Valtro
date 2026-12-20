//! Unit & loopback tests for Phone crypto, QR encoding, wire protocol, and LAN transfers.

use super::crypto::{AesGcm, NONCE_LEN, confirmation_pin, ct_eq, hex_decode, hex_encode, hmac_sha256, sha256};
use super::protocol::{BrowseScope, CallPhase, MobileCall, MobileNotif, MobileOs, PhoneCaps, RemoteEntry, WireMsg};
use super::qr::QrMatrix;
use super::store::{PairSession, PairedDevice, PhoneStore};
use super::transfer::{safe_filename, token_for};

#[test]
fn sha256_and_hmac_match_standard_vectors() {
    assert_eq!(
        hex_encode(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mac = hmac_sha256(&[0x0b; 20], b"Hi There");
    assert_eq!(hex_encode(&mac), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
}

#[test]
fn aes_256_gcm_seals_opens_and_rejects_tampering() {
    let key = [0x42u8; 32];
    let nonce = [0x07u8; NONCE_LEN];
    let cipher = AesGcm::new(&key).unwrap();
    let msg = b"{\"type\":\"ping\",\"ts\":123}";
    let mut sealed = cipher.seal(&nonce, msg, b"PERCH1").unwrap();
    assert_eq!(cipher.open(&nonce, &sealed, b"PERCH1").unwrap(), msg);
    assert!(cipher.open(&nonce, &sealed, b"WRONG").is_err());
    sealed[0] ^= 0xFF;
    assert!(cipher.open(&nonce, &sealed, b"PERCH1").is_err());
}

#[test]
fn qr_encoder_builds_valid_finder_matrix_for_pair_uri() {
    let ps = PairSession::create("pc-0123456789abcdef".into(), "LAPTOP-TEST-STUDIO".into(), "192.168.1.50".into(), 41821, 41822);
    let qr = ps.qr.as_ref().expect("QR matrix fits pairing URI");
    assert!(qr.size == 45 || qr.size == 49);
    // Top-left 7x7 finder outer ring corners must be dark modules.
    assert!(qr.is_dark(0, 0) && qr.is_dark(6, 0) && qr.is_dark(0, 6) && qr.is_dark(6, 6));
    assert!(!qr.is_dark(1, 1) && qr.is_dark(3, 3));
    // Format strips (top-left vs bottom-left/top-right) must match identically.
    let s1: Vec<bool> = (0..=8).filter(|&x| x != 6).map(|x| qr.is_dark(x, 8)).chain((0..=7).rev().filter(|&y| y != 6).map(|y| qr.is_dark(8, y))).collect();
    let s2: Vec<bool> = (0..7).map(|i| qr.is_dark(8, qr.size - 1 - i)).chain((0..8).map(|i| qr.is_dark(qr.size - 8 + i, 8))).collect();
    assert_eq!(s1, s2);
}

#[test]
fn pin_and_store_persist_and_deduplicate_by_device_id() {
    let sec = [9u8; 32];
    let pin_a = confirmation_pin(&sec, "pc-a", "phone-1");
    let pin_b = confirmation_pin(&sec, "pc-a", "phone-1");
    assert_eq!(pin_a, pin_b);
    assert_eq!(pin_a.len(), 6);
    assert!(ct_eq(b"hello", b"hello"));
    assert!(!ct_eq(b"hello", b"world"));

    let mut st = PhoneStore::default();
    st.upsert(PairedDevice {
        id: "p1".into(),
        name: "Pixel 9".into(),
        os: MobileOs::Android,
        secret_hex: hex_encode(&sec),
        last_ip: "192.168.1.2".into(),
        paired_at_ms: 100,
        caps: PhoneCaps::default(),
    });
    st.upsert(PairedDevice {
        id: "p1".into(),
        name: "Pixel 9 Pro".into(),
        os: MobileOs::Android,
        secret_hex: hex_encode(&sec),
        last_ip: "192.168.1.5".into(),
        paired_at_ms: 200,
        caps: PhoneCaps::default(),
    });
    assert_eq!(st.devices.len(), 1);
    assert_eq!(st.devices[0].name, "Pixel 9 Pro");
    assert!(st.remove("p1"));
    assert!(st.devices.is_empty());
}

#[test]
fn protocol_envelopes_and_transfer_tokens_round_trip() {
    let msgs = [
        WireMsg::Notif(MobileNotif {
            id: "n1".into(),
            app: "WhatsApp".into(),
            package: "com.whatsapp".into(),
            title: "Alex".into(),
            body: "On my way".into(),
            time_ms: 42,
            can_reply: true,
        }),
        WireMsg::CallState(MobileCall {
            id: "c1".into(),
            caller: "Sam".into(),
            number: "+15550100".into(),
            phase: CallPhase::Ringing,
            started_at_ms: 1000,
        }),
        WireMsg::BrowseResp {
            scope: BrowseScope::Downloads,
            folder_id: None,
            path_label: String::new(),
            entries: vec![RemoteEntry {
                id: "e1".into(),
                name: "invoice.pdf".into(),
                size: 2048,
                is_dir: false,
                mime: "application/pdf".into(),
                modified_ms: 500,
            }],
        },
    ];
    for m in msgs {
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<WireMsg>(&json).unwrap(), m);
    }
    assert_eq!(safe_filename("../../bad:file?.pdf"), "bad_file_.pdf");
    assert_eq!(hex_decode(&token_for(&[1u8; 32], "push", "a.txt", 10)).unwrap().len(), 32);
    assert!(QrMatrix::encode(b"https://example.com").is_some());
}

#[test]
fn phone_panel_renders_live_files_and_pair_views_cleanly() {
    use super::panel::{PhonePanel, PhoneView};
    use crate::panels::{Panel, PanelId};
    use crate::ui::painter::shot;

    let mut panel = PhonePanel::new();
    panel.pair = Some(PairSession::create("pc-1".into(), "Studio".into(), "192.168.1.10".into(), 41821, 41822));
    panel.notifs.push(MobileNotif {
        id: "n1".into(),
        app: "Messages".into(),
        package: "com.google.android.apps.messaging".into(),
        title: "Sam".into(),
        body: "See you at 6".into(),
        time_ms: 100,
        can_reply: true,
    });
    for (view, name) in [(PhoneView::Live, "tab-phone-live"), (PhoneView::Files, "tab-phone-files"), (PhoneView::Pair, "tab-phone-pair")] {
        panel.view = view;
        shot::tab_as(name, PanelId::Phone, |p, area, hits| panel.draw(p, area, hits));
    }
    // Disconnected hero layout and connected Transfer Hub layout also render cleanly.
    panel.notifs.clear();
    panel.view = PhoneView::Live;
    shot::tab_as("tab-phone-hero", PanelId::Phone, |p, area, hits| {
        panel.draw(p, area, hits);
        assert!(hits.iter().any(|h| matches!(h.action, crate::ui::hit::Action::Phone(super::panel::PhoneAction::OpenBrowserQr))));
    });
}

#[test]
fn encrypted_control_frames_round_trip_over_loopback_tcp() {
    use super::transport::{read_frame, write_encrypted, write_handshake};
    use std::net::{TcpListener, TcpStream};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let secret = [0x5Au8; 32];

    let h = std::thread::spawn(move || {
        let (mut srv, _) = listener.accept().unwrap();
        let (kind, body) = read_frame(&mut srv).unwrap();
        assert_eq!(kind, 0x00);
        assert!(matches!(serde_json::from_slice::<WireMsg>(&body).unwrap(), WireMsg::HelloAck { .. }));
        let (kind2, frame) = read_frame(&mut srv).unwrap();
        assert_eq!(kind2, 0x01);
        let cipher = AesGcm::new(&secret).unwrap();
        let mut nonce = [0u8; NONCE_LEN];
        nonce.copy_from_slice(&frame[..NONCE_LEN]);
        let plain = cipher.open(&nonce, &frame[NONCE_LEN..], b"PERCH1").unwrap();
        serde_json::from_slice::<WireMsg>(&plain).unwrap()
    });

    let mut cli = TcpStream::connect(addr).unwrap();
    write_handshake(&mut cli, &WireMsg::HelloAck { pc_id: "pc".into(), pc_name: "Lab".into(), file_port: 41822 }).unwrap();
    let notif = WireMsg::Notif(MobileNotif {
        id: "k1".into(),
        app: "Signal".into(),
        package: "org.thoughtcrime.securesms".into(),
        title: "Jo".into(),
        body: "Ping".into(),
        time_ms: 99,
        can_reply: true,
    });
    write_encrypted(&mut cli, &secret, &notif).unwrap();
    assert_eq!(h.join().unwrap(), notif);
}

#[test]
fn web_share_token_and_browser_qr_render() {
    let tok = super::web::new_session_token();
    assert_eq!(tok.len(), 32);
    let url = format!("http://192.168.1.10:41823/?t={tok}");
    assert!(QrMatrix::encode(url.as_bytes()).is_some());
    let apk = QrMatrix::encode(b"https://github.com/sandyddeveloper/Valtro/releases/latest/download/Valtro-Companion.apk").unwrap();
    let svg = apk.to_svg();
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
    println!("APK_QR_SVG={svg}");
}
