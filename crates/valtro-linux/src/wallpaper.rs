//! Linux desktop wallpaper setter (`gsettings` / `feh`).

#[cfg(target_os = "linux")]
pub fn set_wallpaper(path: &str) {
    let uri = format!("file://{path}");
    let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.background", "picture-uri", &uri]).spawn();
    let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.background", "picture-uri-dark", &uri]).spawn();
    let _ = std::process::Command::new("feh").args(["--bg-fill", path]).spawn();
}
