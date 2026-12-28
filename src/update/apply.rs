//! Applying staged updates and reporting completion on restart.

use std::path::Path;

use crate::config::data_dir;
use crate::i18n::{tr, trf};
use crate::net;
use crate::setup::install;

use super::state::{self, Attempt, Blocked};
use super::{SETUP, Status, check_now, fetched, folder, status};

/// Outcome read at startup after a self-update attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finished {
    /// This is the new version (carrying the version updated from).
    New { from: String },
    /// The old one had to be started again, with an explanation when known.
    Not(Option<String>),
}

/// Starts the fetched setup; it waits for this program to end, takes its
/// place and starts it again.
pub fn install() -> Result<(), String> {
    let Status::Ready(offer) = status() else { return Err(tr("There is no update").into()) };
    let Some(file) = fetched(&offer) else {
        check_now();
        return Err(tr("The update is being fetched again").into());
    };
    let dir = folder();
    let setup_size = offer.size();
    let setup_sha = if offer.sha256().is_empty() { state::bytes_sha256(&file) } else { offer.sha256().to_string() };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_sha = state::file_sha256(&exe).unwrap_or_default();
    if !exe_sha.is_empty()
        && let Ok(app_bytes) = crate::setup::identity::belonging(&file, true)
        && state::bytes_sha256(&app_bytes) == exe_sha
    {
        let reason = trf("Release {} matches this app already.", &[&offer.version]);
        state::save_blocked(
            &dir,
            &Blocked { version: offer.version, setup_sha256: setup_sha, setup_size, reason: reason.clone() },
        );
        return Err(reason);
    }
    let setup = std::env::temp_dir().join(SETUP);
    state::write_file_retry(&setup, &file).map_err(|e| e.to_string())?;
    let app_dir = exe.parent().ok_or("no folder")?;
    let attempt = Attempt {
        from_version: env!("CARGO_PKG_VERSION").to_string(),
        target_version: offer.version,
        exe_sha256_before: exe_sha,
        setup_sha256: setup_sha,
        setup_size,
    };
    let _ = state::write_attempt(&dir, &attempt);
    install::start_setup(&setup, crate::setup::UPDATE, app_dir).inspect_err(|_| state::clear_attempt(&dir))
}

fn how_it_went(attempt: &Attempt, setup_error: Option<String>) -> Finished {
    let current = env!("CARGO_PKG_VERSION");
    if attempt.from_version.trim() != current {
        return Finished::New { from: attempt.from_version.trim().to_string() };
    }
    if let Some(err) = setup_error {
        return Finished::Not(Some(err));
    }
    if !attempt.target_version.is_empty() && attempt.target_version != current {
        return Finished::Not(Some(trf("Release {} still reports version {}.", &[&attempt.target_version, &current])));
    }
    Finished::Not(None)
}

/// Persists setup error diagnostics into the target app's data folder before relaunch.
pub(crate) fn record_setup_error(app_dir: &Path, err: &str) {
    state::record_setup_error(app_dir, err);
}

/// At the start: tidies up after an update; None: there was none.
pub fn finish() -> Option<Finished> {
    if super::STORE {
        return None;
    }
    if let Some(app) = data_dir().parent() {
        install::tidy(app);
    }
    let dir = folder();
    let (attempt, setup_error) = state::consume_attempt(&dir)?;
    let out = how_it_went(&attempt, setup_error);
    let upgraded = matches!(out, Finished::New { .. });
    match &out {
        Finished::New { .. } => state::clear_blocked(&dir),
        Finished::Not(reason) if !attempt.target_version.is_empty() => state::save_blocked(
            &dir,
            &Blocked {
                version: attempt.target_version,
                setup_sha256: attempt.setup_sha256,
                setup_size: attempt.setup_size,
                reason: reason.clone().unwrap_or_default(),
            },
        ),
        Finished::Not(_) => {}
    }
    net::spawn("update-tidy", move || state::tidy_files(&dir, SETUP, upgraded));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_version_again_means_it_didnt_work() {
        let same = Attempt { from_version: concat!(env!("CARGO_PKG_VERSION"), "\r\n").into(), ..Attempt::default() };
        assert_eq!(how_it_went(&same, None), Finished::Not(None));
        let with_err = Attempt { from_version: env!("CARGO_PKG_VERSION").into(), ..Attempt::default() };
        assert_eq!(how_it_went(&with_err, Some("locked".into())), Finished::Not(Some("locked".into())));
        let bad = Attempt { from_version: env!("CARGO_PKG_VERSION").into(), target_version: "9.9.9".into(), ..Attempt::default() };
        assert!(matches!(how_it_went(&bad, None), Finished::Not(Some(_))));
        assert_eq!(how_it_went(&Attempt { from_version: "0.0.1".into(), ..Attempt::default() }, None), Finished::New { from: "0.0.1".into() });
    }
}
