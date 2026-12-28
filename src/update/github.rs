//! GitHub Releases feed resolution (redirect check + REST API asset & SHA-256 lookup).

use serde::Deserialize;

use super::SETUP;
use super::offer::{Found, Offer, Version, max_size, version_of};
use crate::net::Net;

const RELEASES_LATEST_WEB: &str = "https://github.com/sandyddeveloper/Valtro/releases/latest";
const RELEASES_LATEST_API: &str = "https://api.github.com/repos/sandyddeveloper/Valtro/releases/latest";
const GITHUB_ACCEPT: &str = "application/vnd.github+json";

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// Strips optional leading `v`/`V` and parses a strict `[major, minor, patch]` tuple.
pub(super) fn parse_tag_version(tag: &str) -> Option<(String, Version)> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    Some((trimmed.to_string(), version_of(trimmed)?))
}

/// Extracts the release tag version from a resolved `.../releases/tag/<tag>` URL.
pub(super) fn tag_from_redirect_url(url: &str) -> Option<(String, Version)> {
    let path = url.split(['?', '#']).next()?;
    let idx = path.find("/releases/tag/")?;
    let tag = path[idx + "/releases/tag/".len()..].split('/').next()?;
    parse_tag_version(tag)
}

fn valid_download_url(url: &str) -> bool {
    url.starts_with("https://github.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

fn parse_sha256_digest(digest: Option<&str>) -> String {
    let Some(raw) = digest.and_then(|d| d.trim().strip_prefix("sha256:")) else {
        return String::new();
    };
    let clean = raw.trim().to_ascii_lowercase();
    if clean.len() == 64 && clean.bytes().all(|b| b.is_ascii_hexdigit()) { clean } else { String::new() }
}

/// Parses GitHub Releases API JSON into a verified `Found` release offer.
pub(super) fn parse_release(json: &serde_json::Value, now: Version) -> Found {
    let Ok(rel) = serde_json::from_value::<ApiRelease>(json.clone()) else {
        return Found::Refused;
    };
    if rel.draft || rel.prerelease {
        return Found::Latest;
    }
    let Some((version, ver)) = parse_tag_version(&rel.tag_name) else {
        return Found::Refused;
    };
    if ver <= now {
        return Found::Latest;
    }
    let Some(asset) = rel.assets.into_iter().find(|a| a.name.eq_ignore_ascii_case(SETUP)) else {
        // Release tag may briefly exist before CI finishes attaching Windows assets.
        return Found::Latest;
    };
    if asset.size == 0 || asset.size > max_size() || !valid_download_url(&asset.browser_download_url) {
        return Found::Refused;
    }
    let sha256 = parse_sha256_digest(asset.digest.as_deref());
    Found::Newer(Offer::verified(version, asset.size, sha256, Some(asset.browser_download_url)))
}

/// Fast-paths unchanged latest releases via redirect URL before querying the REST API.
pub(super) fn check_github_offer(net: &Net, now: Version) -> Result<Found, String> {
    if let Ok(Some(final_url)) = net.final_url(RELEASES_LATEST_WEB)
        && let Some((_, ver)) = tag_from_redirect_url(&final_url)
        && ver <= now
    {
        return Ok(Found::Latest);
    }
    let json = net
        .json_with_accept(RELEASES_LATEST_API, Some(GITHUB_ACCEPT))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no GitHub release found".to_string())?;
    Ok(parse_release(&json, now))
}

/// Fetches and parses a specific tag's GitHub Release Markdown body as a What's New fallback.
pub(super) fn fetch_release_notes(net: &Net, version: &str) -> Option<super::changelog::ReleaseEntry> {
    let clean = version.trim_start_matches(['v', 'V']);
    let url = format!("https://api.github.com/repos/sandyddeveloper/Valtro/releases/tags/v{clean}");
    let json = net.json_with_accept(&url, Some(GITHUB_ACCEPT)).ok()??;
    let body = json.get("body").and_then(|v| v.as_str()).unwrap_or_default();
    let date = json.get("published_at").and_then(|v| v.as_str()).unwrap_or_default();
    let entry = super::changelog::parse_markdown_release(clean, date, body);
    (!entry.items.is_empty()).then_some(entry)
}

/// Streams the setup binary from `url` with throttled `Downloading` progress events and validates its digest.
pub(super) fn download_setup(net: &Net, offer: &Offer, url: &str, tx: &crate::events::EventSender) -> Result<Vec<u8>, String> {
    use std::time::{Duration, Instant};
    use crate::events::AppEvent;

    let mut last_pct: Option<u8> = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let file = net
        .bytes_with_progress(url, max_size() as u32, |done, total| {
            let pct = total.filter(|t| *t > 0).map(|t| ((done * 100) / t).min(100) as u8);
            if (pct != last_pct && pct.is_some_and(|p| p % 5 == 0 || p == 100)) || last_emit.elapsed() >= Duration::from_millis(250) {
                last_pct = pct;
                last_emit = Instant::now();
                tx.send(AppEvent::Update(super::Status::Downloading { version: offer.version.clone(), pct }));
            }
        })
        .map_err(|e| e.to_string())?
        .ok_or("the release has no setup")?;
    if !offer.matches(&file) {
        return Err("the setup digest didn't match the release".into());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_url_and_release_json_parse_verified_setup_asset() {
        assert_eq!(
            tag_from_redirect_url("https://github.com/sandyddeveloper/Valtro/releases/tag/v1.3.1?foo=1"),
            Some(("1.3.1".into(), [1, 3, 1]))
        );
        let sample = serde_json::json!({
            "tag_name": "v1.4.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                { "name": "Valtro-Companion.apk", "size": 30227911, "browser_download_url": "https://github.com/sandyddeveloper/Valtro/releases/download/v1.4.0/Valtro-Companion.apk" },
                {
                    "name": "Valtro-Setup.exe",
                    "size": 5250048,
                    "digest": "sha256:1221090F693040DAB2B8BF77163AF5DEB5A6866C43C3A7C113DFD4EE72FCEB3F",
                    "browser_download_url": "https://github.com/sandyddeveloper/Valtro/releases/download/v1.4.0/Valtro-Setup.exe"
                }
            ]
        });
        let Found::Newer(offer) = parse_release(&sample, [1, 3, 0]) else { panic!("expected newer offer") };
        assert_eq!(offer.version, "1.4.0");
        assert_eq!(
            offer.download_url(),
            Some("https://github.com/sandyddeveloper/Valtro/releases/download/v1.4.0/Valtro-Setup.exe")
        );
        assert_eq!(parse_release(&sample, [1, 4, 0]), Found::Latest);
        assert_eq!(parse_release(&sample, [2, 0, 0]), Found::Latest);

        let evil = serde_json::json!({
            "tag_name": "v1.5.0",
            "assets": [{ "name": "Valtro-Setup.exe", "size": 100, "browser_download_url": "https://evil.example/Valtro-Setup.exe" }]
        });
        assert_eq!(parse_release(&evil, [1, 3, 0]), Found::Refused);
    }
}