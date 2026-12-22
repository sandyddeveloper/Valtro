use super::*;
use crate::config::Config;

#[test]
fn option_b_toast_stack_renders_cleanly_for_win10_and_win11() {
    let (cfg, theme) = (Config::default(), Theme::default());
    let spec = cfg.taskbar.style.spec();
    let entries = vec![ToastEntry {
        item: NotifItem {
            id: 1,
            app: "Google Chrome".into(),
            title: "Auto Punch-Out soon".into(),
            body: "At 8:00 PM IST you will be punched out automatically. Open FocusDay to cancel or extend your shift.".into(),
            attribution: "app.focusday.ai".into(),
            ..Default::default()
        },
        remaining_ms: 3500,
        total_ms: Some(5000),
        hovered: true,
        hover_x: None,
        age_label: "now".into(),
        expand_t: 1.0,
        swipe_x: 0.0,
        has_hero: false,
    }];
    let sh = stack_height(&entries, peek_for(&cfg.island));
    crate::ui::painter::shot::take("notif_option_b_toast", CARD_W as u32, sh as u32, |p| {
        let hits = draw_stack(p, RectF { x: 0.0, y: 0.0, w: CARD_W, h: sh }, &theme, spec, &cfg.island, 1200, &entries, &[]);
        assert!(hits.len() >= 6);
        assert!(hits.iter().any(|h| matches!(&h.action, ToastAction::OpenUrl(1, u) if u == "https://app.focusday.ai")));
        assert!(hits.iter().any(|h| h.action == ToastAction::Snooze(1)));
    });
}

#[test]
fn resolve_pills_caps_at_four_and_supports_all_actions() {
    let item = NotifItem {
        id: 9,
        app: "Microsoft Teams".into(),
        title: "Standup".into(),
        body: "Join https://teams.microsoft.com/l/meetup".into(),
        actions: vec!["Open URL".into(), "Reply".into(), "Snooze".into(), "Mark Read".into(), "Dismiss".into()],
        ..Default::default()
    };
    let pills = resolve_pills(&item, 4);
    assert_eq!(pills.len(), 4);
    assert!(matches!(&pills[0].2, ToastAction::OpenUrl(9, u) if u.starts_with("https://teams.microsoft.com")));
    assert_eq!(pills[1].2, ToastAction::Reply(9));
    assert_eq!(pills[2].2, ToastAction::Snooze(9));
    assert_eq!(pills[3].2, ToastAction::MarkRead(9));
    assert_eq!(resolve_pills(&item, 2).len(), 2);
}

#[test]
fn card_height_grows_for_hero_and_hover_expand() {
    let item = NotifItem { id: 1, title: "T".into(), body: "Line 1\nLine 2\nLine 3".into(), ..Default::default() };
    let base = card_height(&item, false, 0.0);
    assert_eq!(card_height(&item, true, 0.0), base + HERO_H);
    assert!(card_height(&item, false, 1.0) > base + 30.0);
}
