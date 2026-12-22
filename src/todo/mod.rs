//! Advanced Todo core: priority, tags, recurrence, subtasks, rich inline parsing, and sorting.

pub mod panel;
#[cfg(test)]
mod panel_tests;
mod parse;
pub mod remind;
pub mod sticky;
mod sticky_draw;
mod sticky_host;
mod sticky_layout;
mod sticky_wnd;
pub mod store;
mod views;

pub use parse::parse_rich;
use serde::{Deserialize, Serialize};

use crate::calendar::dates::Day;
use crate::calendar::words::DAY_MIN;
use crate::config::Rgba;

/// The most tasks there are; more are not taken.
pub const MOST: usize = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Priority {
    #[default]
    None,
    Low,
    Med,
    High,
}

impl Priority {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Low,
            Self::Low => Self::Med,
            Self::Med => Self::High,
            Self::High => Self::None,
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::High => 0,
            Self::Med => 1,
            Self::Low => 2,
            Self::None => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => k!("Normal"),
            Self::Low => k!("Low"),
            Self::Med => k!("Medium"),
            Self::High => k!("High"),
        }
    }

    pub fn color(self) -> Option<Rgba> {
        match self {
            Self::None => None,
            Self::Low => Some(Rgba(0x38, 0xBD, 0xF8, 0xFF)),
            Self::Med => Some(Rgba(0xF5, 0x9E, 0x0B, 0xFF)),
            Self::High => Some(Rgba(0xFF, 0x6B, 0x62, 0xFF)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatRule {
    #[default]
    None,
    Daily,
    Weekdays,
    Weekly,
    Monthly,
}

impl RepeatRule {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Daily,
            Self::Daily => Self::Weekdays,
            Self::Weekdays => Self::Weekly,
            Self::Weekly => Self::Monthly,
            Self::Monthly => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => k!("Once"),
            Self::Daily => k!("Daily"),
            Self::Weekdays => k!("Weekdays"),
            Self::Weekly => k!("Weekly"),
            Self::Monthly => k!("Monthly"),
        }
    }

    /// Computes next scheduled due minute (`> current_due`) for recurring tasks.
    pub fn advance(self, due: i64, now: i64) -> Option<i64> {
        if self == Self::None { return None; }
        let step_day = |at: i64| -> i64 {
            let tod = at.rem_euclid(DAY_MIN);
            let mut d = Day::from_number(at.div_euclid(DAY_MIN));
            match self {
                Self::None => at,
                Self::Daily => Day::from_number(d.number() + 1).number() * DAY_MIN + tod,
                Self::Weekdays => {
                    loop {
                        d = Day::from_number(d.number() + 1);
                        if d.weekday() < 5 { break; }
                    }
                    d.number() * DAY_MIN + tod
                }
                Self::Weekly => Day::from_number(d.number() + 7).number() * DAY_MIN + tod,
                Self::Monthly => {
                    let next_m = crate::calendar::dates::Month { year: d.year, month: d.month }.moved(1);
                    let max_d = (next_m.moved(1).first().number() - next_m.first().number()).max(28) as u8;
                    Day { year: next_m.year, month: next_m.month, day: d.day.min(max_d) }.number() * DAY_MIN + tod
                }
            }
        };
        let mut cur = step_day(due);
        while cur <= now { cur = step_day(cur); }
        Some(cur)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubTask {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    #[serde(default)]
    pub id: u64,
    pub text: String,
    /// Minutes of local time since 1970, as in the calendar's reminders.
    pub due: Option<i64>,
    pub done: bool,
    pub added_ms: u64,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub repeat: RepeatRule,
    #[serde(default)]
    pub subtasks: Vec<SubTask>,
    #[serde(default)]
    pub pinned_paper: bool,
    #[serde(default)]
    pub reminded_at: Option<i64>,
}

/// Open tasks first (pinned -> priority -> scheduled soonest -> newest), then completed newest first.
pub fn ordered(list: &[Todo]) -> Vec<Todo> {
    let mut out = list.to_vec();
    out.sort_by_key(|t| (
        t.done,
        !t.done && !t.pinned_paper,
        if t.done { 0 } else { t.priority.rank() },
        t.done || t.due.is_none(),
        if t.done { 0 } else { t.due.unwrap_or(0) },
        std::cmp::Reverse(t.added_ms),
    ));
    out
}

/// Still open, and its time is over.
pub fn overdue(t: &Todo, now: i64) -> bool {
    !t.done && t.due.is_some_and(|d| d < now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Day = Day { year: 2026, month: 12, day: 7 };
    fn now() -> i64 { TODAY.number() * DAY_MIN + 14 * 60 + 5 }

    fn task(text: &str, due: Option<i64>, done: bool, added_ms: u64) -> Todo {
        Todo {
            id: added_ms, text: text.into(), due, done, added_ms, priority: Priority::None,
            tags: Vec::new(), repeat: RepeatRule::None, subtasks: Vec::new(), pinned_paper: false, reminded_at: None,
        }
    }

    #[test]
    fn inline_tokens_parse_priority_tags_repeat_and_day() {
        let p = parse_rich("pay rent friday !high #home every month", now()).unwrap();
        assert_eq!(p.text, "Pay rent");
        assert_eq!(p.priority, Priority::High);
        assert_eq!(p.tags, ["home"]);
        assert_eq!(p.repeat, RepeatRule::Monthly);
        assert_eq!(p.due.map(|d| d.div_euclid(DAY_MIN) - TODAY.number()), Some(4));
    }

    #[test]
    fn legacy_json_deserializes_with_defaults() {
        let json = r#"[{"text":"buy milk","due":null,"done":false,"added_ms":42}]"#;
        let loaded: Vec<Todo> = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].priority, Priority::None);
        assert!(!loaded[0].pinned_paper);
    }

    #[test]
    fn recurring_task_advances_cleanly() {
        let d = now() + 60;
        assert_eq!(RepeatRule::Daily.advance(d, now()), Some(d + DAY_MIN));
        assert_eq!(RepeatRule::Weekly.advance(d, now()), Some(d + 7 * DAY_MIN));
    }

    #[test]
    fn open_tasks_come_first_then_priority_due_and_overdue() {
        let mut hi = task("hi", None, false, 1);
        hi.priority = Priority::High;
        let list = [task("done", None, true, 9), task("later", Some(now() + DAY_MIN), false, 3), hi];
        let names: Vec<String> = ordered(&list).into_iter().map(|t| t.text).collect();
        assert_eq!(names, ["hi", "later", "done"]);
        assert!(overdue(&task("late", Some(now() - 1), false, 0), now()));
    }
}
