//! Generates and launches the lightweight on-demand Windows hardware sensor helper script.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use crate::config::data_dir;

const HELPER_SCRIPT: &str = include_str!("../../scripts/setup-sensors.ps1");

/// Writes the diagnostic & sensor-resolver PowerShell helper into `data/tools/` and opens it in PowerShell.
pub fn launch_helper() -> Result<(), String> {
    let dir = data_dir().join("tools");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path: PathBuf = dir.join("setup-sensors.ps1");
    std::fs::write(&path, HELPER_SCRIPT).map_err(|e| e.to_string())?;
    let arg = format!("-NoProfile -ExecutionPolicy Bypass -NoExit -File \"{}\"", path.display());
    Command::new("powershell.exe")
        .raw_arg(&arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
