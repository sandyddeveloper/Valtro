//! macOS LaunchAgent (`~/Library/LaunchAgents/dev.sandyddeveloper.valtro.plist`) autostart helper.

pub fn launch_agent_plist(exe_path: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.sandyddeveloper.valtro</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_path}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
"#
    )
}

#[cfg(target_os = "macos")]
pub fn install_launch_agent() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let home = std::env::var("HOME").map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, e))?;
    let dir = std::path::PathBuf::from(home).join("Library/LaunchAgents");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("dev.sandyddeveloper.valtro.plist"), launch_agent_plist(&exe.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_agent_plist_contains_label_and_exe() {
        let p = launch_agent_plist("/Applications/Valtro.app/Contents/MacOS/valtro-mac");
        assert!(p.contains("dev.sandyddeveloper.valtro"));
        assert!(p.contains("/Applications/Valtro.app/Contents/MacOS/valtro-mac"));
    }
}
