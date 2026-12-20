//! Clean keyword search, 8K->4K resolution tiering, and daily rotation logic.

use super::sources::{Picture, parse_wallhaven, wallhaven_query};
use crate::config::WallpaperQuality;
use crate::net::Net;

const MAX_RECENT: usize = 60;
const MIN_LANDSCAPE_RATIO: f64 = 1.45;
const EXCLUSIONS: &str =
    "-poster -text -logo -imax -cover -flyer -typography -actors -actress -cast -banner -magazine -collage -quote -subtitle -credits -merchandise";

/// Fetches Wallhaven candidates across `8K -> 5K -> 4K -> screen` tiers and ranks clean widescreen matches.
pub(super) fn fetch_keyword(
    net: &Net,
    keyword: &str,
    quality: WallpaperQuality,
    size: (u32, u32),
) -> windows::core::Result<Vec<Picture>> {
    let query = keyword_query(keyword);
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let shape = landscape_ratios(size);
    let mut collected = Vec::new();
    for (min, max_pages) in search_tiers(size, quality) {
        if min.0 < 3840 && collected.len() >= 18 {
            break;
        }
        for page in 1..=max_pages {
            let url = wallhaven_query("111", &query, page, min, shape);
            let parsed = match net.json(&url) {
                Ok(Some(v)) => parse_wallhaven(&v),
                Ok(None) => break,
                Err(e) if collected.is_empty() => return Err(e),
                Err(_) => return Ok(rank_and_dedupe(collected, size, 36)),
            };
            let last = parsed.1;
            collected.extend(parsed.0);
            if page >= last {
                break;
            }
        }
    }
    Ok(rank_and_dedupe(collected, size, 36))
}

/// Normalizes a user-supplied topic keyword, collapsing ASCII whitespace.
pub(crate) fn clean_keyword(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for word in raw.split_whitespace() {
        let keep: String = word.chars().filter(|c| !c.is_control()).collect();
        if keep.is_empty() { continue; }
        if !out.is_empty() { out.push(' '); }
        out.push_str(&keep);
    }
    out
}

/// Builds the anti-poster Wallhaven search query for a clean topic keyword.
pub(crate) fn keyword_query(raw: &str) -> String {
    let topic = clean_keyword(raw);
    if topic.is_empty() { return String::new(); }
    format!("{topic} {EXCLUSIONS}")
}

/// Canonical cache key isolating each source, keyword, and quality tier.
pub(crate) fn cache_key(section: &str, keyword: &str, quality: WallpaperQuality) -> String {
    let kw = clean_keyword(keyword).to_ascii_lowercase();
    format!("{section}:{kw}:{}", quality.name())
}

/// Returns ordered `(min_w, min_h, page_cap)` search tiers from 8K down to screen-fit.
pub(crate) fn search_tiers(screen: (u32, u32), quality: WallpaperQuality) -> Vec<((u32, u32), i64)> {
    match quality {
        WallpaperQuality::Best8K => vec![
            ((7680, 4320), 2),
            ((5120, 2880), 2),
            ((3840, 2160), 2),
            ((screen.0.clamp(1920, 2560), screen.1.clamp(1080, 1440)), 1),
        ],
        WallpaperQuality::Native => {
            let w = screen.0.clamp(1280, 3840);
            let h = screen.1.clamp(720, 2160);
            vec![((w, h), 2)]
        }
    }
}

/// Wallhaven `ratios=` filter favouring true desktop widescreen displays.
pub(crate) fn landscape_ratios(screen: (u32, u32)) -> &'static str {
    let aspect = screen.0 as f64 / screen.1.max(1) as f64;
    if aspect >= 2.1 { "21x9,16x9,16x10" } else { "16x9,16x10,21x9" }
}

/// True when the image dimensions are widescreen landscape (rejecting vertical posters).
pub(crate) fn is_landscape(res: (u32, u32)) -> bool {
    if res == (0, 0) { return true; }
    res.0 > res.1 && (res.0 as f64 / res.1.max(1) as f64) >= MIN_LANDSCAPE_RATIO
}

/// Crisp resolution badge label for wallpaper thumbnails.
pub(crate) fn res_badge(res: (u32, u32)) -> Option<&'static str> {
    if res.0 >= 7600 && res.1 >= 4200 {
        Some("8K")
    } else if res.0 >= 5100 && res.1 >= 2800 {
        Some("5K")
    } else if res.0 >= 3800 && res.1 >= 2100 {
        Some("4K")
    } else {
        None
    }
}

/// Ranks landscape candidates with 8K/5K/4K first, deduplicates IDs, and keeps top entries.
pub(crate) fn rank_and_dedupe(items: Vec<Picture>, screen: (u32, u32), limit: usize) -> Vec<Picture> {
    let mut kept = Vec::<Picture>::new();
    for p in items {
        if !is_landscape(p.res) { continue; }
        if kept.iter().any(|k| k.id == p.id) { continue; }
        kept.push(p);
    }
    let target = (screen.0 as f64 / screen.1.max(1) as f64).clamp(1.3, 3.0);
    kept.sort_by(|a, b| score(b, target).cmp(&score(a, target)));
    kept.truncate(limit);
    kept
}

fn score(p: &Picture, target_aspect: f64) -> (u8, u32, u32, u32) {
    let tier = if p.res.0 >= 7600 && p.res.1 >= 4200 {
        4
    } else if p.res.0 >= 5100 && p.res.1 >= 2800 {
        3
    } else if p.res.0 >= 3800 && p.res.1 >= 2100 {
        2
    } else if p.res.0 >= 2500 {
        1
    } else {
        0
    };
    let aspect = p.res.0 as f64 / p.res.1.max(1) as f64;
    let fit = if p.res == (0, 0) {
        0
    } else {
        (1000.0 / (1.0 + (aspect - target_aspect).abs() * 4.0)) as u32
    };
    let mp = (p.res.0 as u64 * p.res.1 as u64 / 100_000) as u32;
    (tier, mp, p.favs, fit)
}

/// Chooses today's wallpaper without repeating recent days while preferring top resolution.
pub(crate) fn pick_daily<'a>(
    pictures: &'a [Picture],
    recent: &[String],
    last_id: &str,
    day: i64,
    key: &str,
) -> Option<&'a Picture> {
    if pictures.is_empty() { return None; }
    let unseen: Vec<&Picture> = pictures
        .iter()
        .filter(|p| p.id != last_id && !recent.iter().any(|r| r == &p.id))
        .collect();
    let pool: Vec<&Picture> = if !unseen.is_empty() {
        unseen
    } else {
        let not_last: Vec<&Picture> = pictures.iter().filter(|p| p.id != last_id).collect();
        if not_last.is_empty() { pictures.iter().collect() } else { not_last }
    };
    // Pick among the highest resolution tier available in the unseen pool.
    let best_tier = pool.iter().map(|p| tier_of(p.res)).max().unwrap_or(0);
    let top: Vec<&Picture> = pool.iter().copied().filter(|p| tier_of(p.res) == best_tier).collect();
    let slice = if top.is_empty() { &pool[..] } else { &top[..] };
    let idx = mix_seed(day, key) % slice.len();
    Some(slice[idx])
}

/// Prepends `picked_id` to recent history, deduplicating and capping length.
pub(crate) fn push_recent(recent: &[String], picked_id: &str) -> Vec<String> {
    let mut next = Vec::with_capacity(recent.len().min(MAX_RECENT) + 1);
    if !picked_id.is_empty() { next.push(picked_id.to_string()); }
    for id in recent {
        if id != picked_id && next.len() < MAX_RECENT {
            next.push(id.clone());
        }
    }
    next
}

fn tier_of(res: (u32, u32)) -> u8 {
    if res.0 >= 7600 && res.1 >= 4200 { 3 }
    else if res.0 >= 5100 && res.1 >= 2800 { 2 }
    else if res.0 >= 3800 && res.1 >= 2100 { 1 }
    else { 0 }
}

fn mix_seed(day: i64, key: &str) -> usize {
    let mut h: u64 = (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01B3);
    }
    (h ^ (h >> 32)) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(id: &str, w: u32, h: u32, favs: u32) -> Picture {
        Picture { id: id.into(), title: String::new(), res: (w, h), favs }
    }

    #[test]
    fn clean_and_build_query_strips_poster_terms() {
        assert_eq!(clean_keyword("  avengers   endgame\n "), "avengers endgame");
        let q = keyword_query("avengers");
        assert!(q.starts_with("avengers "));
        assert!(q.contains("-poster"));
        assert!(q.contains("-logo"));
        assert!(keyword_query("   ").is_empty());
    }

    #[test]
    fn ranks_8k_above_4k_and_drops_portrait_posters() {
        let items = vec![
            pic("poster", 2160, 3840, 999),
            pic("uhd", 3840, 2160, 500),
            pic("eightk", 7680, 4320, 12),
            pic("fivek", 5120, 2880, 80),
            pic("uhd", 3840, 2160, 500),
        ];
        let ranked = rank_and_dedupe(items, (1920, 1080), 20);
        let ids: Vec<&str> = ranked.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["eightk", "fivek", "uhd"]);
    }

    #[test]
    fn badges_match_resolution_tiers() {
        assert_eq!(res_badge((7680, 4320)), Some("8K"));
        assert_eq!(res_badge((5120, 2880)), Some("5K"));
        assert_eq!(res_badge((3840, 2160)), Some("4K"));
        assert_eq!(res_badge((1920, 1080)), None);
    }

    #[test]
    fn daily_pick_rotates_8k_before_falling_back() {
        let pics = vec![
            pic("a8", 7680, 4320, 10),
            pic("b8", 7680, 4320, 8),
            pic("c4", 3840, 2160, 50),
        ];
        let p1 = pick_daily(&pics, &[], "", 100, "keyword:avengers:best8k").unwrap();
        assert!(p1.id == "a8" || p1.id == "b8");
        let p2 = pick_daily(&pics, &[p1.id.clone()], &p1.id, 101, "keyword:avengers:best8k").unwrap();
        assert_ne!(p2.id, p1.id);
        assert!(p2.id == "a8" || p2.id == "b8");
        let p3 = pick_daily(&pics, &[p1.id.clone(), p2.id.clone()], &p2.id, 102, "keyword:avengers:best8k").unwrap();
        assert_eq!(p3.id, "c4");
    }
}
