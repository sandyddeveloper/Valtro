use super::*;

#[test]
fn replaces_a_key_in_its_table_and_keeps_comments() {
    let t = "# mine\n[island]\n# delay\nhover_delay_ms = 250 # fast\nshape = \"hanging\"\n";
    assert_eq!(
        set_value(t, "island", "hover_delay_ms", "400"),
        "# mine\n[island]\n# delay\nhover_delay_ms = 400\nshape = \"hanging\"\n"
    );
}

#[test]
fn key_names_must_match_exactly() {
    let t = "[island]\nhover_delay_ms_x = 1\n";
    assert_eq!(set_value(t, "island", "hover_delay_ms", "2"), "[island]\nhover_delay_ms_x = 1\nhover_delay_ms = 2\n");
}

#[test]
fn inserts_into_an_existing_table_before_the_next_one() {
    let t = "[island]\nshape = \"hanging\"\n\n[popups]\nmic = true\n";
    assert_eq!(
        set_value(t, "island", "dodge", "\"off\""),
        "[island]\nshape = \"hanging\"\ndodge = \"off\"\n\n[popups]\nmic = true\n"
    );
}

#[test]
fn appends_a_missing_table() {
    assert_eq!(set_value("theme = \"glass\"\n", "music", "lyrics", "true"), "theme = \"glass\"\n\n[music]\nlyrics = true\n");
    assert_eq!(set_value("", "music", "lyrics", "true"), "[music]\nlyrics = true\n");
}

#[test]
fn top_level_keys_go_before_the_first_table() {
    let t = "# hi\n[island]\nshape = \"hanging\"\n";
    assert_eq!(set_value(t, "", "theme", "\"black\""), "# hi\ntheme = \"black\"\n[island]\nshape = \"hanging\"\n");
    let t2 = "theme = \"glass\"\n[island]\n";
    assert_eq!(set_value(t2, "", "theme", "\"light\""), "theme = \"light\"\n[island]\n");
}

#[test]
fn a_multi_line_array_is_replaced_whole() {
    let t = "panels = [\n  \"music\",\n  \"clipboard\",\n]\n[island]\n";
    assert_eq!(set_value(t, "", "panels", "[\"music\"]"), "panels = [\"music\"]\n[island]\n");
}

#[test]
fn windows_line_endings_are_kept() {
    let t = "[island]\r\nshape = \"hanging\"\r\n";
    assert_eq!(set_value(t, "island", "shape", "\"floating\""), "[island]\r\nshape = \"floating\"\r\n");
}

#[test]
fn toml_strings_are_escaped() {
    assert_eq!(toml_string(r#"a"b\c"#), r#""a\"b\\c""#);
    assert_eq!(toml_array(&["music".into(), "taskmgr".into()]), "[\"music\", \"taskmgr\"]");
}

#[test]
fn a_comment_does_not_cause_a_duplicate_table() {
    let t = "[music] # player = auto\nlyrics = false\n";
    assert_eq!(set_value(t, "music", "lyrics", "true"), "[music] # player = auto\nlyrics = true\n");
}

#[test]
fn matching_keys_in_a_neighbouring_table_are_left_alone() {
    let t = "[a]\n[b] # x = 2\nx = 2\n";
    assert_eq!(set_value(t, "a", "x", "1"), "[a]\nx = 1\n[b] # x = 2\nx = 2\n");
}

#[test]
fn a_spaced_header_stays_as_written() {
    let t = "[  island\t]  # layout\r\n  dodge = true\r\n";
    assert_eq!(set_value(t, "island", "dodge", "false"), "[  island\t]  # layout\r\n  dodge = false\r\n");
}

#[test]
fn quoted_keys_and_table_names_can_be_changed() {
    let t = "['music']\n\"lyrics\" = false\n'player' = 'auto'\n";
    let t = set_value(t, "music", "lyrics", "true");
    assert_eq!(set_value(&t, "music", "player", "'new'"), "['music']\nlyrics = true\nplayer = 'new'\n");
}

#[test]
fn literal_paths_do_not_end_an_array_early() {
    let t = "paths = [\n  'D:\\music]#demo',\n  'other',\n]\nkeep = true\n";
    assert_eq!(set_value(t, "", "paths", "[]"), "paths = []\nkeep = true\n");
}

#[test]
fn escaped_quotes_and_backslashes_do_not_change_bracket_depth() {
    let t = "items = [\n  \"a\\\"]\",\n  \"tail\\\\\", # ]\n]\nkeep = 1\n";
    assert_eq!(set_value(t, "", "items", "[]"), "items = []\nkeep = 1\n");
}

#[test]
fn nested_array_rows_are_not_table_headers() {
    let t = "[a]\nrows = [\n  [1, 2],\n  [3, 4],\n]\nx = 2\n[b]\nx = 7\n";
    assert_eq!(set_value(t, "a", "x", "5"), t.replacen("x = 2", "x = 5", 1));
}

#[test]
fn pasted_line_breaks_and_control_bytes_round_trip_as_escapes() {
    assert_eq!(toml_string("a\r\nb\tc"), r#""a\r\nb\tc""#);
    assert_eq!(toml_string("café\u{0}\u{7f}"), r#""café\u0000\u007F""#);
    assert_eq!(toml_array(&["a\nb".into()]), r#"["a\nb"]"#);
}
