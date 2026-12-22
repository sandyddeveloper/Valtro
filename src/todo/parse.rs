//! Rich inline task parser: extracts `!high`/`!med`/`!low`, `#tags`, `every day`/`week`/`weekday`/`month`, and natural dates.

use super::{Priority, RepeatRule};
use crate::calendar::dates::Day;
use crate::calendar::words::{self, DAY_MIN};

const MAX_TAGS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTodo {
    pub text: String,
    pub due: Option<i64>,
    pub priority: Priority,
    pub tags: Vec<String>,
    pub repeat: RepeatRule,
}

/// Parses inline metadata (`!high`/`!med`/`!low`, `#tag`, `every day`/`week`/`weekday`/`month`) + natural date.
pub fn parse_rich(input: &str, now: i64) -> Option<ParsedTodo> {
    let raw = input.trim();
    if raw.is_empty() { return None; }
    let mut priority = Priority::None;
    let mut repeat = RepeatRule::None;
    let mut tags = Vec::new();
    let mut kept = Vec::new();
    let words: Vec<&str> = raw.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        let low = w.to_ascii_lowercase();
        if matches!(low.as_str(), "!high" | "!h" | "!1") {
            priority = Priority::High;
        } else if matches!(low.as_str(), "!med" | "!medium" | "!m" | "!2") {
            priority = Priority::Med;
        } else if matches!(low.as_str(), "!low" | "!l" | "!3") {
            priority = Priority::Low;
        } else if let Some(tag) = w.strip_prefix('#').map(|t| t.trim_matches([',', '.', ';']))
            && !tag.is_empty() && tag.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        {
            if tags.len() < MAX_TAGS && !tags.iter().any(|t: &String| t.eq_ignore_ascii_case(tag)) {
                tags.push(tag.to_ascii_lowercase());
            }
        } else if low == "every" && i + 1 < words.len() {
            let nxt = words[i + 1].trim_end_matches([',', '.']).to_ascii_lowercase();
            let hit = match nxt.as_str() {
                "day" | "daily" => Some(RepeatRule::Daily),
                "weekday" | "weekdays" => Some(RepeatRule::Weekdays),
                "week" | "weekly" => Some(RepeatRule::Weekly),
                "month" | "monthly" => Some(RepeatRule::Monthly),
                _ => None,
            };
            if let Some(r) = hit { repeat = r; i += 2; continue; }
            kept.push(w);
        } else if matches!(low.as_str(), "daily" | "weekdays" | "weekly" | "monthly") && repeat == RepeatRule::None {
            repeat = match low.as_str() {
                "daily" => RepeatRule::Daily,
                "weekdays" => RepeatRule::Weekdays,
                "weekly" => RepeatRule::Weekly,
                _ => RepeatRule::Monthly,
            };
        } else {
            kept.push(w);
        }
        i += 1;
    }
    let clean = kept.join(" ");
    let base = if clean.is_empty() { raw } else { clean.as_str() };
    let today = Day::from_number(now.div_euclid(DAY_MIN));
    let (text, mut due) = match words::read(base, today, now) {
        Ok((what, at)) => (what, Some(at)),
        Err(_) => (base.into(), None),
    };
    if repeat != RepeatRule::None && due.is_none() {
        due = Some(today.number() * DAY_MIN + 9 * 60);
        if due.is_some_and(|d| d <= now) { due = repeat.advance(due.unwrap(), now); }
    }
    Some(ParsedTodo { text, due, priority, tags, repeat })
}
