//! Watches the `data/` directory and notifies the UI thread on `config.toml` changes.

use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::HSTRING;

use crate::events::{AppEvent, EventSender};
use crate::log;

const DEBOUNCE: Duration = Duration::from_millis(200);

/// Background watcher that triggers `AppEvent::ConfigChanged` on directory writes.
pub struct ConfigWatcher;

impl ConfigWatcher {
    /// Spawns a dedicated thread blocking on Windows filesystem change notifications.
    pub fn start(dir: PathBuf, tx: EventSender) {
        let spawned = std::thread::Builder::new().name("config-watch".into()).spawn(move || unsafe {
            let handle = match FindFirstChangeNotificationW(
                &HSTRING::from(dir.as_os_str()),
                false,
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
            ) {
                Ok(h) => h,
                Err(err) => {
                    log::debug(&format!("config watch unavailable: {err}"));
                    return;
                }
            };
            while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
                std::thread::sleep(DEBOUNCE);
                tx.send(AppEvent::ConfigChanged);
                if FindNextChangeNotification(handle).is_err() {
                    break;
                }
            }
            let _ = FindCloseChangeNotification(handle);
        });
        if let Err(err) = spawned {
            log::debug(&format!("config watch thread failed: {err}"));
        }
    }
}

pub fn spawn(dir: PathBuf, tx: EventSender) {
    ConfigWatcher::start(dir, tx);
}
