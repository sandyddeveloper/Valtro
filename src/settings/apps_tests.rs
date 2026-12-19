use super::*;

#[test]
fn hiding_and_showing_an_assistant_writes_the_list_once_each() {
    let mut cfg = Config::default();
    let hidden = hidden_after(&cfg, "poe", false).expect("hidden");
    assert_eq!(hidden, vec!["poe".to_string()]);
    cfg.ai.hidden = hidden;
    assert_eq!(hidden_after(&cfg, "poe", true), Some(vec![]));
}

#[test]
fn the_last_assistant_shown_stays() {
    let mut cfg = Config::default();
    cfg.ai.hidden = LINKS.iter().skip(1).map(|l| l.id.to_string()).collect();
    assert_eq!(hidden_after(&cfg, LINKS[0].id, false), None);
}

#[test]
fn an_assistant_is_added_once_and_only_while_there_is_room() {
    let mut cfg = Config::default();
    let jan = AiApp { name: "Jan".into(), target: r"shell:AppsFolder\Jan.ai!App".into() };
    let list = apps_after_adding(&cfg, jan.clone()).expect("added");
    cfg.ai.apps = list;
    assert_eq!(apps_after_adding(&cfg, jan), None, "already there");
    cfg.ai.apps = (0..7).map(|i| AiApp { name: format!("S{i}"), target: format!("https://s{i}.example.com/") }).collect();
    assert_eq!(apps_after_adding(&cfg, AiApp { name: "X".into(), target: "https://x.example.com/".into() }), None, "full");
    assert_eq!(apps_after_adding(&Config::default(), AiApp { name: "X".into(), target: "cmd /c x".into() }), None, "not openable");
}

#[test]
fn chips_stay_inside_the_card_and_heights_grow_with_them() {
    let r = RectF { x: 0.0, y: 0.0, w: 600.0, h: 400.0 };
    for i in 0..20 {
        let c = chip_at(r, TOP, i);
        assert!(c.x >= INSET - 0.01 && c.x + c.w <= r.w - INSET + 0.01);
    }
    let mut cfg = Config::default();
    let before = assistants_height(&cfg, r.w);
    cfg.ai.apps = (0..4).map(|i| AiApp { name: format!("S{i}"), target: format!("https://s{i}.example.com/") }).collect();
    assert!(assistants_height(&cfg, r.w) > before);
}
