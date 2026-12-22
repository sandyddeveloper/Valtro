//! Interactive checklist parsing, toggling, and strip rendering for the Notes Desktop Modal.

use super::desktop_draw::{DeskAction, DeskHit};
use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

const MINT: Rgba = Rgba(0x34, 0xD3, 0x99, 0xFF);
const MAX_VISIBLE_ROWS: usize = 4;
const ROW_H: f32 = 22.0;
const HEAD_H: f32 = 26.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckTask {
    /// 0-based line index inside `text.split('\n')`.
    pub line_idx: usize,
    pub done: bool,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckSummary {
    pub tasks: Vec<CheckTask>,
    pub done: usize,
    pub total: usize,
}

/// Parses all `- [ ] `, `- [x] `, and `- [X] ` lines in `text`.
pub fn parse_tasks(text: &str) -> CheckSummary {
    let mut tasks = Vec::new();
    let mut done = 0usize;
    for (line_idx, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            tasks.push(CheckTask { line_idx, done: false, label: rest.to_string() });
        } else if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
            done += 1;
            tasks.push(CheckTask { line_idx, done: true, label: rest.to_string() });
        }
    }
    let total = tasks.len();
    CheckSummary { tasks, done, total }
}

/// Toggles `- [ ] ` <-> `- [x] ` on line `line_idx`, preserving indentation and `\r\n` endings.
pub fn toggle_task(text: &str, line_idx: usize) -> Option<String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let line = lines.get_mut(line_idx)?;
    let has_cr = line.ends_with('\r');
    let body = line.strip_suffix('\r').unwrap_or(line.as_str());
    let trimmed = body.trim_start();
    let lead = body.len() - trimmed.len();
    let prefix = &body[..lead];
    let suffix = if has_cr { "\r" } else { "" };

    let replacement = if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
        format!("{prefix}- [x] {rest}{suffix}")
    } else if let Some(rest) = trimmed.strip_prefix("- [x] ").or_else(|| trimmed.strip_prefix("- [X] ")) {
        format!("{prefix}- [ ] {rest}{suffix}")
    } else {
        return None;
    };
    *line = replacement;
    Some(lines.join("\n"))
}

pub fn progress_ratio(summary: &CheckSummary) -> f32 {
    if summary.total == 0 {
        0.0
    } else {
        (summary.done as f32 / summary.total as f32).clamp(0.0, 1.0)
    }
}

/// Height in DIPs required for the interactive Checklist Strip (0 when note has no tasks).
pub fn strip_height(summary: &CheckSummary) -> f32 {
    if summary.total == 0 {
        0.0
    } else {
        HEAD_H + (summary.tasks.len().min(MAX_VISIBLE_ROWS) as f32) * ROW_H + 10.0
    }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// Renders the compact interactive Checklist Strip with live progress bar and clickable rows.
pub fn draw_checklist_strip(p: &mut Painter, r: RectF, theme: &Theme, summary: &CheckSummary, hits: &mut Vec<DeskHit>) {
    if summary.total == 0 {
        return;
    }
    p.round_rect(r, 10.0, faint(theme.text, 0x10));
    p.round_rect_stroke(r, 10.0, 1.0, faint(theme.text, 0x1C));

    let all_done = summary.done == summary.total;
    let bar_color = if all_done { MINT } else { theme.accent };
    let head = RectF { x: r.x + 10.0, y: r.y + 4.0, w: r.w - 20.0, h: HEAD_H - 4.0 };
    p.icon('\u{E73A}', RectF { w: 16.0, ..head }, 11.0, bar_color);
    p.text(
        tr("Checklist"),
        RectF { x: head.x + 20.0, w: 80.0, ..head },
        &TextStyle { size: 11.0, weight: 700, color: theme.text, ..TextStyle::default() },
    );

    let count_lbl = trf("{} / {} done", &[&summary.done, &summary.total]);
    let right_extra = if summary.total > MAX_VISIBLE_ROWS { 64.0 } else { 0.0 };
    if summary.total > MAX_VISIBLE_ROWS {
        p.text(
            &trf("+{} more", &[&(summary.total - MAX_VISIBLE_ROWS)]),
            RectF { x: head.x + head.w - 60.0, w: 60.0, ..head },
            &TextStyle { size: 10.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() },
        );
    }
    let count_r = RectF { x: head.x + head.w - right_extra - 94.0, w: 90.0, ..head };
    p.text(
        &count_lbl,
        count_r,
        &TextStyle { size: 10.5, weight: 600, color: if all_done { MINT } else { theme.subtext }, align: Align::Right, mono: true, ..TextStyle::default() },
    );

    let bar_x = head.x + 100.0;
    let bar_w = (count_r.x - bar_x - 10.0).max(40.0);
    let bar = RectF { x: bar_x, y: head.y + head.h * 0.5 - 2.5, w: bar_w, h: 5.0 };
    p.progress(bar, progress_ratio(summary), bar_color);

    let mut y = r.y + HEAD_H + 3.0;
    for task in summary.tasks.iter().take(MAX_VISIBLE_ROWS) {
        let row = RectF { x: r.x + 8.0, y, w: r.w - 16.0, h: ROW_H };
        p.round_rect(row, 6.0, faint(if task.done { MINT } else { theme.text }, if task.done { 0x16 } else { 0x0A }));
        let glyph = if task.done { '\u{E73A}' } else { '\u{E739}' };
        p.icon(glyph, RectF { x: row.x + 4.0, w: 20.0, ..row }, 11.5, if task.done { MINT } else { theme.accent });
        let txt_c = if task.done { theme.subtext } else { theme.text };
        let lbl = if task.label.trim().is_empty() { tr("Untitled task") } else { task.label.as_str() };
        p.text(
            lbl,
            RectF { x: row.x + 26.0, w: row.w - 34.0, ..row },
            &TextStyle { size: 11.5, weight: if task.done { 400 } else { 500 }, color: txt_c, ellipsis: true, ..TextStyle::default() },
        );
        hits.push(DeskHit { rect: row, action: DeskAction::ToggleCheck(task.line_idx) });
        y += ROW_H;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tasks_handles_indented_mixed_case_and_ignores_plain_lines() {
        let text = "# Sprint\n- [ ] Ship feature\n  - [x] Write tests\n- [X] Review PR\nRegular note line\n";
        let s = parse_tasks(text);
        assert_eq!(s.total, 3);
        assert_eq!(s.done, 2);
        assert_eq!(s.tasks[0], CheckTask { line_idx: 1, done: false, label: "Ship feature".into() });
        assert_eq!(s.tasks[1], CheckTask { line_idx: 2, done: true, label: "Write tests".into() });
        assert_eq!(s.tasks[2], CheckTask { line_idx: 3, done: true, label: "Review PR".into() });
    }

    #[test]
    fn toggle_task_flips_both_ways_and_preserves_indent_and_crlf() {
        let text = "Title\r\n  - [ ] First\r\n- [X] Second\r\n";
        let t1 = toggle_task(text, 1).unwrap();
        assert_eq!(t1, "Title\r\n  - [x] First\r\n- [X] Second\r\n");
        let t2 = toggle_task(&t1, 2).unwrap();
        assert_eq!(t2, "Title\r\n  - [x] First\r\n- [ ] Second\r\n");
        let t3 = toggle_task(&t2, 1).unwrap();
        assert_eq!(t3, "Title\r\n  - [ ] First\r\n- [ ] Second\r\n");
    }

    #[test]
    fn toggle_task_returns_none_for_non_checkbox_or_oob_line() {
        let text = "# Heading\n- [ ] Task";
        assert_eq!(toggle_task(text, 0), None);
        assert_eq!(toggle_task(text, 5), None);
    }

    #[test]
    fn progress_and_strip_height_scale_with_task_count() {
        assert_eq!(progress_ratio(&CheckSummary::default()), 0.0);
        assert_eq!(strip_height(&CheckSummary::default()), 0.0);
        let s = parse_tasks("- [x] One\n- [ ] Two\n- [ ] Three\n- [ ] Four\n- [ ] Five");
        assert!((progress_ratio(&s) - 0.2).abs() < 1e-4);
        assert_eq!(strip_height(&s), HEAD_H + 4.0 * ROW_H + 10.0);
    }
}
