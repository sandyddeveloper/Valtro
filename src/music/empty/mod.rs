//! The Music tab while nothing plays: a record at rest, what played last,
//! and where to start something.

mod render;
#[cfg(test)]
mod tests;

pub use render::draw;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::i18n::{tr, trf};
use crate::music::panel::app_name;
use crate::render::device::RenderDevice;
use crate::taskbar::icons::{opens, shell_icon};
use crate::taskbar::pins;
use crate::ui::brand::Brand;

const PILLS: usize = 3;
const ICON_PX: i32 = 32;

/// Music apps, by the names Windows gives them.
const APPS: [(&str, &str); 4] = [
    ("Spotify", r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
    ("Spotify", r"shell:AppsFolder\Spotify"),
    ("Apple Music", r"shell:AppsFolder\AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"),
    ("Media Player", r"shell:AppsFolder\Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
];
pub(super) const SPOTIFY_WEB: &str = "https://open.spotify.com/";
pub(super) const YOUTUBE_MUSIC: &str = "https://music.youtube.com/";
pub(super) const YOUTUBE: &str = "https://www.youtube.com/";
const SITES: [(&str, &str); 2] = [("YouTube Music", YOUTUBE_MUSIC), ("YouTube", YOUTUBE)];
const APPS_FOLDER: &str = "shell:AppsFolder\\";

/// Somewhere to start something.
pub struct Place {
    pub(super) name: Option<String>,
    pub target: String,
    pub(super) icon: Option<ID2D1Bitmap1>,
}

impl Place {
    pub(super) fn logo(&self) -> Option<Brand> {
        logo(&self.target)
    }
}

/// What played last, until the app is closed.
#[derive(Clone)]
pub struct Last {
    pub title: String,
    pub artist: String,
    pub art: Option<ID2D1Bitmap1>,
}

impl Last {
    /// Formats the subtitle describing the previous track, or a fallback prompt.
    pub(super) fn second_line(last: Option<&Last>) -> String {
        match last {
            Some(l) if !l.title.is_empty() && !l.artist.is_empty() => trf("Last: {} · {}", &[&l.title, &l.artist]),
            Some(l) if !l.title.is_empty() => trf("Last: {}", &[&l.title]),
            _ => tr("Whatever you start shows up here").into(),
        }
    }
}

/// What the followed player's button opens: its Applications folder entry,
/// or a pinned shortcut for the same program. A player named only by its exe
/// (ytm-rs.exe) has no entry there; its pin does.
fn player_target(player: &str, pinned: &[String], there: impl Fn(&str) -> bool) -> Option<String> {
    if player.is_empty() {
        return None;
    }
    let app = format!("{APPS_FOLDER}{player}");
    if there(&app) {
        return Some(app);
    }
    if there(player) {
        return Some(player.to_string());
    }
    pinned.iter().find(|e| same_program(e, player) && there(e)).cloned()
}

/// Whether a pin opens the program `player` names, by app id or exe name.
fn same_program(entry: &str, player: &str) -> bool {
    let k = pins::keys_for(entry);
    let name = |p: &str| std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().to_lowercase());
    k.aumid.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(player))
        || match (k.exe.as_deref().and_then(name), name(player)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
}

/// What to offer: the player the island follows (or one music app that is on
/// this PC, falling back to Spotify Web), then websites, which work on every PC.
pub(super) fn choose(there: impl Fn(&str) -> bool, player: &str, pinned: &[String]) -> Vec<(String, String)> {
    let followed = player_target(player, pinned, &there).map(|t| (app_name(player), t));
    let desktop_spotify = std::env::var_os("APPDATA").map(|p| std::path::PathBuf::from(p).join(r"Spotify\Spotify.exe").to_string_lossy().into_owned());
    let app = followed
        .or_else(|| APPS.into_iter().find(|(_, t)| there(t)).map(|(n, t)| (n.to_string(), t.to_string())))
        .or_else(|| desktop_spotify.filter(|p| there(p)).map(|p| ("Spotify".to_string(), p)))
        .or_else(|| Some(("Spotify".to_string(), SPOTIFY_WEB.to_string())));
    app.into_iter().chain(SITES.iter().map(|(n, t)| (n.to_string(), t.to_string()))).take(PILLS).collect()
}

pub fn places(dev: &RenderDevice, player: &str, pinned: &[String], icons_only: bool) -> Vec<Place> {
    choose(opens, player, pinned)
        .into_iter()
        .map(|(name, target)| Place {
            icon: if logo(&target).is_some() { None } else { shell_icon(dev, &target, ICON_PX).ok() },
            name: (!icons_only).then_some(name),
            target,
        })
        .collect()
}

/// A website's logo; apps bring their own icon.
fn logo(target: &str) -> Option<Brand> {
    match target {
        SPOTIFY_WEB => Some(Brand::Spotify),
        YOUTUBE_MUSIC => Some(Brand::YouTubeMusic),
        YOUTUBE => Some(Brand::YouTube),
        _ => None,
    }
}
