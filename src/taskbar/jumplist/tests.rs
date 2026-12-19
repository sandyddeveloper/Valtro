use super::icons_launch::on_this_pc;
use super::uwp::{ms_appx_rel, resolve_ms_appdata, stays_inside};
use super::*;

pub(super) fn test_item(label: &str, args: &str) -> JumpItem {
    JumpItem {
        label: label.to_string(),
        icon_location: None,
        icon_target: None,
        icon_pidl: None,
        action: JumpAction::Uwp { aumid: "App!Id".to_string(), args: args.to_string() },
    }
}

#[test]
fn appid_hash_matches_windows_jump_list_file_names() {
    assert_eq!(appid_hash("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
    assert_eq!(appid_hash("microsoft.windows.explorer"), "f01b4d95cf55d32a");
    assert_eq!(appid_hash("Chrome"), "5d696d521de238c3");
    assert_eq!(appid_hash("308046B0AF4A39CB"), "6824f4a902c78fbd");
    let short = (0..1000).map(|n| format!("app{n}")).find(|s| appid_hash(s).len() < 16).expect("has <16 hex hash");
    let h = appid_hash(&short);
    assert!(h.len() < 16 && !h.starts_with('0'), "unexpected hash: {h}");
}

#[test]
fn known_folder_normalization_picks_the_longest_matching_prefix() {
    let folders = vec![
        (r"C:\Windows".to_string(), "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
        (r"C:\Windows\System32".to_string(), "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
        (r"C:\Program Files".to_string(), "{6D809377-6AF0-444B-8957-A3773F02200E}"),
    ];
    assert_eq!(
        normalize_known_folder(r"c:\windows\system32\notepad.exe", &folders),
        Some(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe".to_string())
    );
    assert_eq!(
        normalize_known_folder(r"C:\Program Files\App\app.exe", &folders),
        Some(r"{6D809377-6AF0-444B-8957-A3773F02200E}\App\app.exe".to_string())
    );
    assert_eq!(normalize_known_folder(r"D:\Tools\tool.exe", &folders), None);
}

#[test]
fn candidate_app_ids_prefer_aumid_and_explorer_id_without_duplicates() {
    let folders = vec![(r"C:\Windows".to_string(), "{F38BF404-1D43-42F2-9305-67DE0B28FC23}")];
    assert_eq!(
        candidate_app_ids(Some("MyApp.Id"), Some("shell:AppsFolder\\MyApp.Id"), r"C:\Apps\my.exe", &folders),
        vec!["MyApp.Id", r"C:\Apps\my.exe"]
    );
    assert_eq!(
        candidate_app_ids(None, None, r"C:\Windows\explorer.exe", &folders),
        vec![
            "Microsoft.Windows.Explorer",
            r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\explorer.exe",
            r"C:\Windows\explorer.exe",
        ]
    );
    assert_eq!(
        candidate_app_ids(Some("MSTeams_8wekyb3d8bbwe!MSTeams.Work"), None, "", &folders),
        vec!["MSTeams_8wekyb3d8bbwe!MSTeams.Work", "MSTeams_8wekyb3d8bbwe!MSTeams"]
    );
}

#[test]
fn dest_list_v6_parses_pinned_and_recent_entries_and_handles_truncation() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&6u32.to_le_bytes());
    buf.extend_from_slice(&2u32.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&[0u8; 20]);

    let push_entry = |out: &mut Vec<u8>, id: u64, access: f32, time: u64, pin: i32, name: &str| {
        let start = out.len();
        out.resize(start + 130, 0);
        out[start + 88..start + 96].copy_from_slice(&id.to_le_bytes());
        out[start + 96..start + 100].copy_from_slice(&access.to_bits().to_le_bytes());
        out[start + 100..start + 108].copy_from_slice(&time.to_le_bytes());
        out[start + 108..start + 112].copy_from_slice(&pin.to_le_bytes());
        let units: Vec<u16> = name.encode_utf16().collect();
        out[start + 128..start + 130].copy_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
    };

    push_entry(&mut buf, 0x10, 2.0, 100, -1, r"C:\Docs\recent.txt");
    push_entry(&mut buf, 0x20, 5.0, 50, 0, r"C:\Docs\pinned.txt");

    let parsed = parse_dest_list(&buf).expect("valid dest list");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].entry_id, 0x10);
    assert_eq!(parsed[0].pin_position, -1);
    assert_eq!(parsed[0].label, r"C:\Docs\recent.txt");
    assert_eq!(parsed[1].entry_id, 0x20);
    assert_eq!(parsed[1].pin_position, 0);

    let (pinned, recent, frequent) = split_dest_entries(&parsed);
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].entry_id, 0x20);
    assert_eq!(recent[0].entry_id, 0x10);
    assert_eq!(frequent[0].entry_id, 0x10);

    assert!(parse_dest_list(&[1, 2, 3]).is_none());
}

#[test]
fn dest_list_v3_skips_extra_property_block_for_web_documents() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&6u32.to_le_bytes());
    buf.extend_from_slice(&2u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&[0u8; 20]);

    let push_entry = |out: &mut Vec<u8>, id: u64, name: &str, extra_len: u32| {
        let start = out.len();
        out.resize(start + 130, 0);
        out[start + 88..start + 96].copy_from_slice(&id.to_le_bytes());
        out[start + 108..start + 112].copy_from_slice(&(-1i32).to_le_bytes());
        let units: Vec<u16> = name.encode_utf16().collect();
        out[start + 128..start + 130].copy_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&extra_len.to_le_bytes());
        out.resize(out.len() + extra_len as usize, 0xAB);
    };

    push_entry(&mut buf, 0x11, "https://contoso.sharepoint.com/doc.docx", 24);
    push_entry(&mut buf, 0x22, r"C:\Docs\after.docx", 0);

    let parsed = parse_dest_list(&buf).expect("valid dest list with extra property block");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].entry_id, 0x11);
    assert_eq!(parsed[1].entry_id, 0x22);
    assert_eq!(parsed[1].label, r"C:\Docs\after.docx");
}

#[test]
fn files_of_one_name_in_two_folders_are_both_listed() {
    let file = |target: Option<&str>| JumpItem {
        label: "index.html".into(),
        icon_location: None,
        icon_target: target.map(Into::into),
        icon_pidl: None,
        action: JumpAction::Pidl(vec![1]),
    };
    let recent = vec![file(Some("C:\\a\\index.html")), file(Some("C:\\b\\index.html")), file(Some("c:\\A\\index.html")), file(None)];
    let list = combine_sections(Vec::new(), false, Vec::new(), recent, Vec::new());
    assert_eq!(list.sections[0].items.len(), 2);
}

#[test]
fn a_package_path_never_leaves_its_folder() {
    assert!(stays_inside("Assets\\logo.png"));
    for bad in ["", "..\\x.png", "C:\\x.png", "\\\\host\\share\\x.png", "\\x.png"] {
        assert!(!stays_inside(bad), "{bad}");
    }
    assert_eq!(ms_appx_rel("ms-appx:///C:/x.png"), None);
    assert_eq!(resolve_ms_appdata("ms-appdata:///local///host/x.png", "C:\\L", "fam"), None);
}

#[test]
fn network_paths_are_not_waited_for() {
    assert!(!on_this_pc("\\\\server\\share\\a.docx") && !on_this_pc("//server/a"));
    assert!(on_this_pc("C:\\Windows\\explorer.exe") && on_this_pc("shell32.dll"));
}

#[test]
fn custom_destinations_known_category_splices_and_deduplicates() {
    let custom = vec![
        CustomCategory::Known(KnownCategory::Recent),
        CustomCategory::Tasks(vec![test_item("New private window", "-private-window")]),
    ];
    let pinned = vec![test_item("Pinned file", "a.txt")];
    let recent = vec![test_item("Pinned file", "a.txt"), test_item("Other file", "b.txt")];
    let list = combine_sections(custom, true, pinned, recent, Vec::new());
    assert_eq!(list.sections.len(), 3);
    assert_eq!(list.sections[0].title, "Pinned");
    assert_eq!(list.sections[1].title, "Recent");
    assert_eq!(list.sections[1].items.len(), 1);
    assert_eq!(list.sections[1].items[0].label, "Other file");
    assert_eq!(list.sections[2].title, "Tasks");
}

#[test]
fn tasks_are_preserved_even_when_recent_items_exceed_the_budget() {
    let recent: Vec<JumpItem> = (0..12).map(|i| test_item(&format!("Doc {i}"), &format!("{i}.txt"))).collect();
    let tasks = vec![
        test_item("New tab", "-new-tab"),
        test_item("New window", "-new-window"),
        test_item("Private", "-private-window"),
    ];
    let custom = vec![CustomCategory::Known(KnownCategory::Recent), CustomCategory::Tasks(tasks)];
    let list = combine_sections(custom, true, Vec::new(), recent, Vec::new());
    assert_eq!(list.sections.len(), 2);
    assert_eq!(list.sections[0].title, "Recent");
    assert_eq!(list.sections[1].title, "Tasks");
    assert_eq!(list.sections[1].items.len(), 3);
    let total: usize = list.sections.iter().map(|s| s.items.len()).sum();
    assert!(total <= MAX_TOTAL_ITEMS);
}
