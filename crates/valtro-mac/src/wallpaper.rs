//! macOS Wallpaper switcher (`System Events` desktop picture).

#[cfg(target_os = "macos")]
pub fn set_wallpaper(path: &str) {
    let script = format!("tell application \"System Events\" to tell every desktop to set picture to POSIX file \"{path}\"");
    let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
}

#[cfg(target_os = "macos")]
pub fn fetch_daily_wallpaper() -> Option<String> {
    let dir = crate::settings::data_dir().join("wallpapers");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join("daily.jpg");
    let ok = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "12", "https://picsum.photos/3840/2160", "-o"])
        .arg(&dest)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        let p = dest.to_string_lossy().into_owned();
        set_wallpaper(&p);
        Some(p)
    } else {
        None
    }
}
