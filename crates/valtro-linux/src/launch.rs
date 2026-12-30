//! Linux `~/.config/autostart/valtro.desktop` installer.

#[cfg(target_os = "linux")]
use crate::settings::desktop_entry;

#[cfg(target_os = "linux")]
pub fn install_autostart() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let home = std::env::var("HOME").map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, e))?;
    let dir = std::path::PathBuf::from(home).join(".config/autostart");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("valtro.desktop"), desktop_entry(&exe.to_string_lossy()))
}
