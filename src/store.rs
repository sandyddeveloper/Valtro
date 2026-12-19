//! Microsoft Store package differences (`--features store`, built by `scripts/store.ps1`).
//! Windows installs, updates, and removes Store builds, storing user files in ApplicationData.

use std::path::PathBuf;
use std::sync::OnceLock;

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Storage::ApplicationData;
use windows::Win32::System::Recovery::{
    RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT, RegisterApplicationRestart,
};
use windows::core::{HSTRING, Result};

use crate::log;

/// True when compiled with the `store` Cargo feature.
pub const STORE: bool = cfg!(feature = "store");

/// Startup task ID matching `package/store/AppxManifest.xml`.
const TASK: &str = "PixelPerch";

/// Encapsulates Store-package filesystem, startup task, and restart behaviors.
pub struct StoreEnvironment;

impl StoreEnvironment {
    /// Returns the package local folder when running as a Store build, or `None` otherwise.
    pub fn local_folder() -> Option<PathBuf> {
        static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
        if !STORE {
            return None;
        }
        let resolve = || {
            let folder = ApplicationData::Current().ok()?.LocalFolder().ok()?;
            Some(PathBuf::from(folder.Path().ok()?.to_os_string()))
        };
        FOUND.get_or_init(resolve).clone()
    }

    /// Requests enabling or disabling the packaged startup task asynchronously.
    pub fn set_start_with_windows(enabled: bool) {
        crate::net::spawn("startup", move || {
            if let Err(err) = Self::apply_startup_task(enabled) {
                log::debug(&format!("start with windows failed: {err}"));
            }
        });
    }

    fn apply_startup_task(enabled: bool) -> Result<()> {
        let task = StartupTask::GetAsync(&HSTRING::from(TASK))?.join()?;
        match (enabled, task.State()?) {
            (true, StartupTaskState::Disabled) => task.RequestEnableAsync()?.join().map(drop),
            (false, StartupTaskState::Enabled) => task.Disable(),
            _ => Ok(()),
        }
    }

    /// Registers the Store app to relaunch automatically after a Store update.
    pub fn register_restart_after_updates() {
        if !STORE {
            return;
        }
        let flags = RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT;
        if let Err(err) = unsafe { RegisterApplicationRestart(None, flags) } {
            log::debug(&format!("restart after updates not set: {err}"));
        }
    }
}

pub fn folder() -> Option<PathBuf> {
    StoreEnvironment::local_folder()
}

pub fn start_with_windows(on: bool) {
    StoreEnvironment::set_start_with_windows(on);
}

pub fn come_back_after_updates() {
    StoreEnvironment::register_restart_after_updates();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_names_the_same_startup_task() {
        let manifest = include_str!("../package/store/AppxManifest.xml");
        assert!(manifest.contains(&format!("TaskId=\"{TASK}\"")));
    }
}
