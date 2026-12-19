use super::super::convert::{Kind, Outcome, convert as convert_files};
use super::*;

fn wav() -> Vec<u8> {
    let data: Vec<u8> = (0..22_050u32).flat_map(|i| ((f64::from(i) * 0.06).sin() * 8_000.0).to_le_bytes16()).collect();
    let mut b = b"RIFF".to_vec();
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(44_100u32.to_le_bytes());
    b.extend(88_200u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

trait Bytes16 {
    fn to_le_bytes16(self) -> [u8; 2];
}
impl Bytes16 for f64 {
    fn to_le_bytes16(self) -> [u8; 2] {
        (self as i16).to_le_bytes()
    }
}

#[test]
fn a_sound_becomes_every_format_offered_for_sounds() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let dir = std::env::temp_dir().join(format!("np-media-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let from = dir.join("tone.wav");
    std::fs::write(&from, wav()).unwrap();
    let go = AtomicBool::new(false);
    let one = |p: &Path| vec![p.to_string_lossy().into_owned()];
    for to in [To::Mp3, To::M4a, To::Flac, To::Wav] {
        let o = convert_files(&one(&from), Kind::Sound, to, &go, &|_| {});
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
        assert!(o.made[0].ends_with(to.ending()) && std::fs::metadata(&o.made[0]).unwrap().len() > 1_000, "{to:?}");
    }
    let bad = dir.join("bad.mp3");
    std::fs::write(&bad, b"no sound here").unwrap();
    let o = convert_files(&one(&bad), Kind::Sound, To::Wav, &go, &|_| {});
    assert!(o.made.is_empty() && o.failed == one(&bad) && !o.why.is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_smaller_film_keeps_its_shape() {
    assert_eq!(small_size(1920, 1080), (1280, 720));
    assert_eq!(small_size(1080, 1920), (720, 1280));
    assert_eq!(small_size(2560, 1080), (1706, 720));
    assert_eq!(small_size(640, 360), (640, 360));
    assert_eq!(small_size(641, 361).0 % 2, 0);
    assert_eq!(small_rate(9_000_000, (1920, 1080), (1280, 720)), 4_000_000);
    assert_eq!(small_rate(1_000_000, (640, 360), (640, 360)), 1_000_000);
}

#[test]
#[ignore]
fn a_film_is_converted_and_can_be_stopped() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let from = std::path::PathBuf::from(std::env::var("NP_FILM").expect("NP_FILM"));
    let files = vec![from.to_string_lossy().into_owned()];
    let there = || std::fs::read_dir(from.parent().unwrap()).unwrap().count();
    let before = there();
    let go = std::sync::Arc::new(AtomicBool::new(false));
    for to in [To::Mp4Small, To::Mp4, To::Mp3, To::Wav] {
        let steps = std::sync::atomic::AtomicU32::new(0);
        let t = std::time::Instant::now();
        let o = convert_files(&files, Kind::Video, to, &go, &|_| {
            steps.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
        println!("{to:?}: {} steps, {:?}, {} bytes", steps.load(Ordering::Relaxed), t.elapsed(), std::fs::metadata(&o.made[0]).unwrap().len());
        std::fs::remove_file(&o.made[0]).unwrap();
    }
    let later = go.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        later.store(true, Ordering::Relaxed);
    });
    assert_eq!(convert_files(&files, Kind::Video, To::Mp4Small, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
    assert_eq!(there(), before);
}
