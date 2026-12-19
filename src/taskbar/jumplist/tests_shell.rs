use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::custom::CUSTOM_FOOTER;
use super::destlist::read_automatic_destinations;
use super::shell::query_doc_list;
use super::tests::test_item;
use super::uwp::{ms_appx_rel, resolve_ms_appdata, scaled_asset_candidates};
use super::*;
use crate::taskbar::tasks::TaskWindow;

#[test]
fn custom_destinations_hides_automatic_recent_unless_requested() {
    let recent = vec![test_item("Recent item", "")];
    let tasks = vec![test_item("Open task", "t")];
    let with_custom = combine_sections(vec![CustomCategory::Tasks(tasks)], true, Vec::new(), recent.clone(), Vec::new());
    assert_eq!(with_custom.sections.len(), 1);
    assert_eq!(with_custom.sections[0].title, "Tasks");

    let auto_only = combine_sections(Vec::new(), false, Vec::new(), recent, Vec::new());
    assert_eq!(auto_only.sections.len(), 1);
    assert_eq!(auto_only.sections[0].title, "Recent");
}

#[test]
fn headerless_custom_category_keeps_empty_title_and_custom_items() {
    let presence: Vec<JumpItem> = (0..8).map(|i| test_item(&format!("Status {i}"), &format!("--status-{i}"))).collect();
    let up_next = vec![test_item("Meeting", "meet")];
    let tasks = vec![test_item("New chat", "chat"), test_item("Settings", "settings")];
    let custom = vec![
        CustomCategory::Named { title: " ".into(), items: presence },
        CustomCategory::Named { title: "Up next".into(), items: up_next },
        CustomCategory::Named { title: "Tasks".into(), items: tasks },
    ];
    let list = combine_sections(custom, true, Vec::new(), Vec::new(), Vec::new());
    assert_eq!(list.sections.len(), 3);
    assert_eq!(list.sections[0].title, "");
    assert_eq!(list.sections[0].items.len(), 8);
    assert_eq!(list.sections[1].title, "Up next");
    assert_eq!(list.sections[1].items.len(), 1);
    assert_eq!(list.sections[2].title, "Tasks");
    assert_eq!(list.sections[2].items.len(), 2);
}

#[test]
fn raw_protocol_uris_are_recognized_and_filtered() {
    assert!(is_raw_uri("slack://channel/?id=C12345"));
    assert!(is_raw_uri("https://example.com/path"));
    assert!(is_raw_uri("tel:4442727"));
    assert!(is_raw_uri("ms-settings:display"));
    assert!(is_raw_uri("knownfolder:{754AC886-DF64-4CBA-86B5-F7FBF4FBCEF5}"));
    assert!(is_raw_uri("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"));
    assert!(!is_raw_uri("Open new window"));
    assert!(!is_raw_uri("Meeting 15:30"));
    assert!(!is_raw_uri(r"C:\Docs\notes.txt"));
    assert!(!is_raw_uri("http: not a scheme slash"));
}

#[test]
fn path_labels_are_shortened_to_their_file_or_folder_name() {
    assert_eq!(clean_item_label(r"C:\Users\name\Desktop\sv.xml"), "sv.xml");
    assert_eq!(clean_item_label(r"C:\Projects\MyFolder\"), "MyFolder");
    assert_eq!(clean_item_label(r"\\server\share\notes.txt"), "notes.txt");
    assert_eq!(clean_item_label(r"C:\"), r"C:\");
    assert_eq!(clean_item_label("Open new private window"), "Open new private window");
}

#[test]
fn uwp_logo_uris_resolve_and_expand_scale_variants() {
    assert_eq!(
        resolve_ms_appdata("ms-appdata:///local/JumpList/New%20Chat.png", r"C:\Local", "Pkg_abc"),
        Some(PathBuf::from(r"C:\Local\Packages\Pkg_abc\LocalState\JumpList\New Chat.png"))
    );
    assert_eq!(resolve_ms_appdata("ms-appdata:///local/../secret.png", r"C:\Local", "Pkg_abc"), None);
    assert_eq!(ms_appx_rel("ms-appx:///Design/Assets/NewCall.png"), Some(r"Design\Assets\NewCall.png".to_string()));
    assert_eq!(ms_appx_rel("ms-appx://host/Assets/NewCall.png"), Some(r"Assets\NewCall.png".to_string()));
    let cands = scaled_asset_candidates(Path::new(r"C:\Pkg\NewCall.png"));
    assert_eq!(cands[0], PathBuf::from(r"C:\Pkg\NewCall.png"));
    assert_eq!(cands[1], PathBuf::from(r"C:\Pkg\NewCall.scale-200.png"));
}

#[test]
fn custom_destinations_parses_known_category_and_rejects_bad_version_or_oversized() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&2u32.to_le_bytes());
    bytes.extend_from_slice(&CUSTOM_FOOTER.to_le_bytes());
    assert_eq!(parse_custom_destinations(&bytes), Some(vec![CustomCategory::Known(KnownCategory::Recent)]));

    bytes[0] = 99;
    assert_eq!(parse_custom_destinations(&bytes), None);

    let oversized = vec![0u8; MAX_FILE_BYTES as usize + 1];
    assert_eq!(parse_custom_destinations(&oversized), None);
}

#[test]
#[ignore]
fn live_windows_jump_lists_parse_cleanly() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let deadline = Instant::now() + Duration::from_secs(2);
    let doc_exp_recent = query_doc_list("Microsoft.Windows.Explorer", ADLT_RECENT, deadline).len();
    let doc_exp_freq = query_doc_list("Microsoft.Windows.Explorer", ADLT_FREQUENT, deadline).len();
    println!("IApplicationDocumentLists explorer: recent={doc_exp_recent}, frequent={doc_exp_freq}");

    let explorer_win = TaskWindow { hwnd: 1, title: String::new(), aumid: Some("Microsoft.Windows.Explorer".into()), exe: r"C:\Windows\explorer.exe".into() };
    let jl = load_for_group(Some(&explorer_win), None);
    let exp_items: usize = jl.sections.iter().map(|s| s.items.len()).sum();
    println!("explorer: sections={}, items={}", jl.sections.len(), exp_items);
    assert!(exp_items > 0, "Explorer should have Jump List items");

    let ff_win = TaskWindow { hwnd: 2, title: String::new(), aumid: Some("308046B0AF4A39CB".into()), exe: String::new() };
    let ff = load_for_group(Some(&ff_win), None);
    println!("firefox: sections={}, items={}", ff.sections.len(), ff.sections.iter().map(|s| s.items.len()).sum::<usize>());

    let wa_win = TaskWindow { hwnd: 3, title: String::new(), aumid: Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into()), exe: String::new() };
    let wa = load_for_group(Some(&wa_win), None);
    let wa_items: Vec<&JumpItem> = wa.sections.iter().flat_map(|s| s.items.iter()).collect();
    let wa_uwp = wa_items.iter().filter(|it| matches!(it.action, JumpAction::Uwp { .. })).count();
    let wa_icons = wa_items.iter().filter(|it| it.icon_location.is_some()).count();
    println!("whatsapp: sections={}, items={}, uwp={}, icons={}", wa.sections.len(), wa_items.len(), wa_uwp, wa_icons);

    let teams_win = TaskWindow { hwnd: 4, title: String::new(), aumid: Some("MSTeams_8wekyb3d8bbwe!MSTeams.Work".into()), exe: String::new() };
    let teams = load_for_group(Some(&teams_win), None);
    println!("teams: sections={}, items={}", teams.sections.len(), teams.sections.iter().map(|s| s.items.len()).sum::<usize>());
}

#[test]
#[ignore]
fn live_all_jump_lists_have_clean_labels() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let recent = PathBuf::from(appdata).join(r"Microsoft\Windows\Recent");
    let custom_dir = recent.join("CustomDestinations");
    let auto_dir = recent.join("AutomaticDestinations");

    let mut hashes = std::collections::HashSet::<String>::new();
    for (dir, ext) in [(&custom_dir, ".customDestinations-ms"), (&auto_dir, ".automaticDestinations-ms")] {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                if let Some(name) = e.file_name().to_str()
                    && let Some(h) = name.strip_suffix(ext)
                {
                    hashes.insert(h.to_string());
                }
            }
        }
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    let (mut total_items, mut bad_uri, mut bad_path) = (0usize, 0usize, 0usize);
    for h in &hashes {
        let (c, a) = (custom_dir.join(format!("{h}.customDestinations-ms")), auto_dir.join(format!("{h}.automaticDestinations-ms")));
        let has_custom = c.is_file();
        let custom = if has_custom && within_size_cap(&c) {
            std::fs::read(&c).ok().and_then(|b| parse_custom_destinations(&b)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let (pinned, rec, freq) = if a.is_file() && within_size_cap(&a) {
            read_automatic_destinations(&a, true, true, deadline).unwrap_or_default()
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let jl = combine_sections(custom, has_custom, pinned, rec, freq);
        for sec in jl.sections {
            for it in sec.items {
                total_items += 1;
                if is_raw_uri(&it.label) {
                    bad_uri += 1;
                }
                let b = it.label.as_bytes();
                let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
                if drive || it.label.starts_with(r"\\") {
                    bad_path += 1;
                }
            }
        }
    }
    println!("audited {} apps, {} total items: bad_uri={}, bad_path={}", hashes.len(), total_items, bad_uri, bad_path);
    assert_eq!(bad_uri, 0, "no raw URIs or knownfolder/CLSID labels");
    assert_eq!(bad_path, 0, "no full filesystem paths in labels");
}
