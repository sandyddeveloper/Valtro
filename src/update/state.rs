//! Persistent update attempt tracking, failure diagnostics, and loop prevention.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::offer::Offer;
use crate::phone::crypto::{Sha256, hex_encode};

pub(super) const ATTEMPT_FILE: &str = "attempt.json";
pub(super) const LEGACY_FROM: &str = "from.txt";
pub(super) const BLOCKED_FILE: &str = "blocked.json";
pub(super) const LAST_ERROR_FILE: &str = "last_error.txt";

/// Recorded metadata for an in-flight self-update before relaunch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Attempt {
    pub from_version: String,
    #[serde(default)]
    pub target_version: String,
    #[serde(default)]
    pub exe_sha256_before: String,
    #[serde(default)]
    pub setup_sha256: String,
    #[serde(default)]
    pub setup_size: u64,
}

/// Persistent block entry for a release that matched the running binary or failed to apply.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Blocked {
    pub version: String,
    #[serde(default)]
    pub setup_sha256: String,
    #[serde(default)]
    pub setup_size: u64,
    #[serde(default)]
    pub reason: String,
}

/// Computes lowercase hex SHA-256 of an in-memory buffer.
pub(super) fn bytes_sha256(bytes: &[u8]) -> String {
    hex_encode(&crate::phone::crypto::sha256(bytes))
}

/// Streams a file on disk into a lowercase hex SHA-256 digest.
pub(super) fn file_sha256(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex_encode(&hasher.finish()))
}

/// Persists `attempt` cleanly in `dir`, clearing stale leftovers from earlier runs.
pub(super) fn write_attempt(dir: &Path, attempt: &Attempt) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let _ = fs::remove_file(dir.join(LAST_ERROR_FILE));
    let _ = fs::remove_file(dir.join(LEGACY_FROM));
    let json = serde_json::to_vec(attempt).map_err(io::Error::other)?;
    fs::write(dir.join(ATTEMPT_FILE), json)
}

/// Removes in-flight attempt markers from `dir`.
pub(super) fn clear_attempt(dir: &Path) {
    for name in [ATTEMPT_FILE, LEGACY_FROM, LAST_ERROR_FILE] {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Writes `err` into `app_dir/data/update/last_error.txt` so the restarted app reports why `--update` failed.
pub(super) fn record_setup_error(app_dir: &Path, err: &str) {
    let dir = app_dir.join("data").join("update");
    if fs::create_dir_all(&dir).is_ok() {
        let _ = fs::write(dir.join(LAST_ERROR_FILE), err);
    }
}

/// Writes `bytes` to `path` with short retries in case an AV scanner holds a prior file briefly.
pub(super) fn write_file_retry(path: &Path, bytes: &[u8]) -> io::Result<()> {
    for _ in 0..10 {
        match fs::write(path, bytes) {
            Ok(()) => return Ok(()),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    }
    fs::write(path, bytes)
}

/// Removes temporary installers in `%TEMP%` and cleans `dir` without wiping `blocked.json`.
pub(super) fn tidy_files(dir: &Path, setup_name: &str, remove_cached_setup: bool) {
    let temp = std::env::temp_dir();
    for _ in 0..20 {
        let setup = temp.join(setup_name);
        let uninst = temp.join("Valtro-Uninstall.exe");
        let _ = fs::remove_file(&uninst);
        if !setup.exists() || fs::remove_file(&setup).is_ok() {
            if remove_cached_setup {
                let _ = fs::remove_file(dir.join(setup_name));
            }
            let _ = fs::remove_dir(dir);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    crate::log::debug("update: its temporary installer is still in use");
}

/// Reads and immediately deletes pending attempt + setup error markers so nothing replays later.
pub(super) fn consume_attempt(dir: &Path) -> Option<(Attempt, Option<String>)> {
    let err = fs::read_to_string(dir.join(LAST_ERROR_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let attempt = fs::read_to_string(dir.join(ATTEMPT_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<Attempt>(&s).ok())
        .or_else(|| {
            fs::read_to_string(dir.join(LEGACY_FROM)).ok().map(|s| Attempt {
                from_version: s.trim().to_string(),
                ..Attempt::default()
            })
        });
    clear_attempt(dir);
    attempt.map(|a| (a, err))
}

/// Records a broken or duplicate release so `try_auto_install` does not loop on it across restarts.
pub(super) fn save_blocked(dir: &Path, blocked: &Blocked) {
    if fs::create_dir_all(dir).is_ok()
        && let Ok(json) = serde_json::to_vec(blocked)
    {
        let _ = fs::write(dir.join(BLOCKED_FILE), json);
    }
}

/// Clears any persistent auto-update block once an upgrade succeeds.
pub(super) fn clear_blocked(dir: &Path) {
    let _ = fs::remove_file(dir.join(BLOCKED_FILE));
}

/// True when `offer` matches the persisted failed/identical release on disk.
pub(super) fn is_blocked(dir: &Path, offer: &Offer) -> bool {
    let Ok(raw) = fs::read_to_string(dir.join(BLOCKED_FILE)) else {
        return false;
    };
    let Ok(b) = serde_json::from_str::<Blocked>(&raw) else {
        return false;
    };
    if b.version != offer.version {
        return false;
    }
    let same_sha =
        b.setup_sha256.is_empty() || offer.sha256().is_empty() || b.setup_sha256.eq_ignore_ascii_case(offer.sha256());
    let same_size = offer.size() == 0 || b.setup_size == 0 || b.setup_size == offer.size();
    same_sha && same_size
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::offer::{Found, read, SIGNED};

    struct TempDir(std::path::PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!("valtro-upd-state-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn sample_offer() -> Offer {
        let json = serde_json::from_str(SIGNED).unwrap();
        let Found::Newer(o) = read(json, [0, 0, 0]) else { panic!() };
        o
    }

    #[test]
    fn consume_attempt_clears_attempt_legacy_from_and_error_immediately() {
        let d = temp_dir("consume");
        let a = Attempt {
            from_version: "1.3.2".into(),
            target_version: "1.3.3".into(),
            exe_sha256_before: "abc".into(),
            setup_sha256: "def".into(),
            setup_size: 42,
        };
        write_attempt(&d.0, &a).unwrap();
        fs::write(d.0.join(LEGACY_FROM), "1.3.2").unwrap();
        fs::write(d.0.join(LAST_ERROR_FILE), "swap busy").unwrap();

        let (got, err) = consume_attempt(&d.0).unwrap();
        assert_eq!(got, a);
        assert_eq!(err.as_deref(), Some("swap busy"));
        assert!(!d.0.join(ATTEMPT_FILE).exists());
        assert!(!d.0.join(LEGACY_FROM).exists());
        assert!(!d.0.join(LAST_ERROR_FILE).exists());
        assert!(consume_attempt(&d.0).is_none());
    }

    #[test]
    fn blocked_stops_identical_release_but_allows_new_hash_or_version() {
        let d = temp_dir("blocked");
        let o = sample_offer();
        save_blocked(
            &d.0,
            &Blocked {
                version: o.version.clone(),
                setup_sha256: o.sha256().to_string(),
                setup_size: o.size(),
                reason: "same version".into(),
            },
        );
        assert!(is_blocked(&d.0, &o));

        let reuploaded = Offer::verified(o.version.clone(), o.size(), "deadbeef".into(), None);
        assert!(!is_blocked(&d.0, &reuploaded));

        let newer = Offer::verified("9.9.9".into(), o.size(), o.sha256().to_string(), None);
        assert!(!is_blocked(&d.0, &newer));
    }

    #[test]
    fn streaming_file_sha256_matches_memory_digest() {
        let d = temp_dir("sha");
        let f = d.0.join("sample.bin");
        fs::write(&f, b"abc").unwrap();
        assert_eq!(
            file_sha256(&f).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(bytes_sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
