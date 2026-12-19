use super::ops::{free, remove_files};
use super::*;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("np-setup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn it_gets_a_folder_of_its_own() {
    assert_eq!(folder_in(Path::new(r"D:\Apps")), Path::new(r"D:\Apps\PixelPerch"));
    assert_eq!(folder_in(Path::new(r"D:\")), Path::new(r"D:\PixelPerch"));
    assert_eq!(folder_in(Path::new(r"D:\Apps\pixelperch")), Path::new(r"D:\Apps\pixelperch"));
    let d = folder("own");
    std::fs::write(d.join(EXE), "x").unwrap();
    assert_eq!(folder_in(&d), d);
    let _ = std::fs::remove_dir_all(&d);
}

fn put(program: &[u8], dir: &Path) -> io::Result<()> {
    stage(program, dir).and_then(|_| swap(dir))
}

#[test]
fn a_folder_it_cant_be_in_shows_before_anything_is_closed() {
    let d = folder("unfit");
    std::fs::write(d.join("file"), "x").unwrap();
    assert!(stage(b"one", &d.join("file").join("PixelPerch")).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_new_version_takes_the_place_and_settings_stay() {
    let d = folder("put").join("PixelPerch");
    put(b"one", &d).unwrap();
    std::fs::create_dir_all(d.join("data")).unwrap();
    std::fs::write(d.join("data").join("config.toml"), "theme").unwrap();
    put(b"two", &d).unwrap();
    assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"two");
    assert_eq!(std::fs::read(d.join("data").join("config.toml")).unwrap(), b"theme");
    tidy(&d);
    patiently(|| if d.join(OLD).exists() { Err(io::ErrorKind::ResourceBusy.into()) } else { Ok(()) }).unwrap();
    assert!(!d.join(NEW).exists());
    let _ = std::fs::remove_dir_all(d.parent().unwrap());
}

#[test]
fn a_running_program_can_be_replaced() {
    let d = folder("running");
    std::fs::copy(r"C:\Windows\System32\PING.EXE", d.join(EXE)).unwrap();
    let mut child = Command::new(d.join(EXE)).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let busy = free(&d.join(EXE)).is_err();
    let done = put(b"new", &d);
    let _ = child.kill();
    let _ = child.wait();
    done.unwrap();
    assert!(busy && free(&d.join(EXE)).is_ok());
    assert_eq!(std::fs::read(d.join(EXE)).unwrap(), b"new");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn removing_leaves_what_isnt_ours() {
    let fill = |d: &Path| {
        std::fs::create_dir_all(d.join("data")).unwrap();
        std::fs::write(d.join(EXE), "x").unwrap();
        std::fs::write(d.join("data").join("a"), "x").unwrap();
    };
    let d = folder("remove");
    fill(&d);
    remove_files(&d, false).unwrap();
    assert!(d.join("data").join("a").exists() && !d.join(EXE).exists());
    fill(&d);
    std::fs::write(d.join("mine.txt"), "x").unwrap();
    remove_files(&d, true).unwrap();
    assert!(d.join("mine.txt").exists() && !d.join("data").exists());
    std::fs::remove_file(d.join("mine.txt")).unwrap();
    fill(&d);
    remove_files(&d, true).unwrap();
    assert!(!d.exists());
}
