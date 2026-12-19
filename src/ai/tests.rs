use super::*;

fn app(name: &str, target: &str) -> AiApp {
    AiApp { name: name.into(), target: target.into() }
}

#[test]
fn by_default_the_tab_shows_the_fourteen_assistants_in_order() {
    let t = tiles(&AiCfg::default());
    assert_eq!(t.len(), LINKS.len());
    assert_eq!(t[0].name, "ChatGPT");
    assert!(t.iter().all(|t| matches!(t.face, Face::Brand(_))));
}

#[test]
fn hidden_ones_go_and_added_ones_come_after_the_rest() {
    let cfg = AiCfg {
        hidden: vec!["poe".into(), "grok".into()],
        apps: vec![app("Claude", r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude"), app("Phind", "https://www.phind.com/")],
        ..Default::default()
    };
    let t = tiles(&cfg);
    assert_eq!(t.len(), 14);
    assert!(!t.iter().any(|t| t.name == "Poe" || t.name == "Grok"));
    assert_eq!(t[12].face, Face::App(r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude".into()));
    assert_eq!(t[13].face, Face::Site);
}

#[test]
fn targets_that_are_not_a_page_an_app_or_a_program_are_left_out() {
    for bad in ["javascript:alert(1)", "file:///C:/x.exe", "cmd /c del", r"C:\x.bat", "https://", "notepad.exe", r#"C:\a".exe"#] {
        assert!(!opens(bad), "{bad}");
    }
    for good in ["https://claude.ai/", "http://localhost.test:8080/x", r"shell:AppsFolder\Microsoft.Copilot_8wekyb3d8bbwe!App", r"C:\Apps\LM Studio\LM Studio.exe", r"D:\x\Jan.lnk"] {
        assert!(opens(good), "{good}");
    }
}

#[test]
fn the_tab_never_has_more_tiles_than_it_has_room_for() {
    let cfg = AiCfg { apps: (0..20).map(|i| app(&format!("S{i}"), &format!("https://s{i}.example.com/"))).collect(), ..Default::default() };
    assert_eq!(tiles(&cfg).len(), MAX_TILES);
    assert!(!has_room(&cfg));
    assert!(has_room(&AiCfg::default()));
}

#[test]
fn a_pasted_link_is_named_after_its_site() {
    assert_eq!(from_paste("  https://chat.mistral.ai/chat \n"), Some(app("Mistral", "https://chat.mistral.ai/chat")));
    assert_eq!(from_paste("https://www.phind.com").map(|a| a.name), Some("Phind".into()));
    assert_eq!(from_paste("https://claude.ai/new").map(|a| a.name), Some("Claude".into()));
    assert_eq!(from_paste("just some words"), None);
    assert_eq!(from_paste("javascript:alert(1)"), None);
    assert_eq!(from_paste("https://a.com/\nhttps://b.com/"), None);
}

#[test]
fn a_pasted_program_path_is_kept_only_when_the_file_is_there() {
    let exe = std::env::current_exe().unwrap().to_string_lossy().to_string();
    let got = from_paste(&format!("\"{exe}\"")).expect("this test's own program");
    assert_eq!(got.target, exe);
    assert!(!got.name.is_empty());
    assert_eq!(from_paste(r"C:\nowhere\none.exe"), None);
}

#[test]
fn assistants_are_told_by_whole_words_in_their_names() {
    for yes in ["Claude", "ChatGPT", "LM Studio", "Jan", "Perplexity - Ask Anything", "Microsoft Copilot"] {
        assert!(looks_like_assistant(yes), "{yes}");
    }
    for no in ["Microsoft Edge", "Janitor", "Notepad", "Poetry", "Calculator"] {
        assert!(!looks_like_assistant(no), "{no}");
    }
}

#[test]
fn found_lists_assistants_not_added_yet_once_each() {
    let apps = vec![
        ("Notepad".to_string(), "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".to_string()),
        ("Claude".to_string(), "Claude_pzs8sxrjxfjjc!Claude".to_string()),
        ("ChatGPT".to_string(), "OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0!ChatGPT".to_string()),
        ("ChatGPT".to_string(), "OpenAI.ChatGPT_other!App".to_string()),
    ];
    let cfg = AiCfg { apps: vec![app("Claude", r"shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude")], ..Default::default() };
    let f = found(&apps, &cfg);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].name, "ChatGPT");
    assert!(f[0].target.starts_with(APPS_FOLDER));
}

#[test]
fn added_ones_are_written_so_the_config_reads_them_back() {
    let list = vec![app("Say \"hi\"", r"C:\Apps\x.exe"), app("Phind", "https://www.phind.com/")];
    let text = crate::settings::edit::set_value("", "ai", "apps", &apps_toml(&list));
    let cfg = crate::config::parse(&text).expect("parses");
    assert_eq!(cfg.ai.apps, list);
    assert_eq!(apps_toml(&[]), "[]");
}

#[test]
fn custom_order_mixes_built_in_and_added_assistants() {
    let phind = app("Phind", "https://www.phind.com/");
    let cfg = AiCfg {
        order: vec![app_order_key(&phind.target), "kimi".into(), "claude".into()],
        apps: vec![phind],
        ..Default::default()
    };
    let list = tiles(&cfg);
    assert_eq!(list[0].name, "Phind");
    assert_eq!(list[1].name, "Kimi");
    assert_eq!(list[2].name, "Claude");
    assert_eq!(list[3].name, "ChatGPT");
}

#[test]
fn reordering_keeps_hidden_assistants_in_place() {
    let saved = ["chatgpt", "poe", "claude"].map(String::from);
    let shown = ["claude", "chatgpt", "gemini"].map(String::from);
    assert_eq!(reordered(&saved, &shown), ["claude", "poe", "chatgpt", "gemini"]);
}
