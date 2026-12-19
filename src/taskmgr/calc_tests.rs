use std::collections::HashMap;

use super::calc::*;
use crate::config::SortBy;

fn raw(pid: u32, ct: u64, image: &str, cpu: u64, mem: u64) -> ProcRaw {
    ProcRaw { id: ProcId { pid, create_time: ct }, image: image.into(), cpu_100ns: cpu, private_ws: mem }
}

fn row(key: &str, cpu: f32, mem: u64) -> AppRow {
    AppRow {
        key: key.into(),
        display: key.into(),
        exe_path: None,
        procs: vec![],
        cpu,
        mem,
        protected: false,
        admin: false,
    }
}

#[test]
fn cpu_percent_normalises_by_cpus() {
    assert_eq!(cpu_percent(0, 10_000_000, 10_000_000, 4), 25.0);
}

#[test]
fn cpu_percent_zero_on_counter_reset() {
    assert_eq!(cpu_percent(500, 100, 10_000_000, 4), 0.0);
    assert_eq!(cpu_percent(0, 100, 0, 4), 0.0);
    assert_eq!(cpu_percent(0, 99_000_000, 10_000_000, 1), 100.0);
}

#[test]
fn group_sums_chrome_processes() {
    let prev = HashMap::from([(ProcId { pid: 1, create_time: 1 }, 0), (ProcId { pid: 2, create_time: 1 }, 0)]);
    let cur = [raw(1, 1, "chrome.exe", 5_000_000, 100), raw(2, 1, "Chrome.exe", 5_000_000, 50)];
    let rows = group(&prev, &cur, 10_000_000, 2);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].key.as_str(), rows[0].mem, rows[0].procs.len()), ("chrome.exe", 150, 2));
    assert_eq!(rows[0].cpu, 50.0);
}

#[test]
fn new_process_contributes_zero_cpu_first_sample() {
    let rows = group(&HashMap::new(), &[raw(9, 1, "new.exe", 9_000_000, 1)], 10_000_000, 1);
    assert_eq!(rows[0].cpu, 0.0);
}

#[test]
fn proc_id_distinguishes_reused_pid() {
    let prev = HashMap::from([(ProcId { pid: 7, create_time: 1 }, 1_000)]);
    let rows = group(&prev, &[raw(7, 2, "a.exe", 9_000_000, 1)], 10_000_000, 1);
    assert_eq!(rows[0].cpu, 0.0, "a new process with a reused pid starts from zero");
}

#[test]
fn a_name_matches_best_from_its_start_then_a_word_then_anywhere_then_in_order() {
    assert_eq!(match_score("Discord", "dis"), Some(0));
    assert_eq!(match_score("Google Chrome", "chr"), Some(1));
    assert_eq!(match_score("notepad.exe", "pad"), Some(2));
    assert_eq!(match_score("Visual Studio Code", "vsc"), Some(3));
    assert_eq!(match_score("Spotify", "xyz"), None);
    assert_eq!(match_score("Spotify", ""), None);
}

#[test]
fn a_search_looks_through_every_app_best_match_first() {
    let named = |key: &str, display: &str, mem: u64| AppRow { display: display.into(), ..row(key, 0.0, mem) };
    let rows = vec![
        named("code.exe", "Visual Studio Code", 900),
        named("codec.exe", "Codec host", 10),
        named("x.exe", "Other", 5),
    ];
    let found: Vec<String> = find_rows(rows, "code", 5).into_iter().map(|r| r.key).collect();
    // Both start with it: the bigger first; the third doesn't match.
    assert_eq!(found, ["code.exe", "codec.exe"]);
}

#[test]
fn top_n_sorts_by_memory_with_ties_by_name() {
    let rows = vec![row("b", 1.0, 10), row("a", 2.0, 10), row("c", 0.0, 99)];
    let top: Vec<_> = top_n(rows, SortBy::Memory, 2).into_iter().map(|r| r.key).collect();
    assert_eq!(top, ["c", "a"]);
}

#[test]
fn top_n_sorts_by_cpu_then_memory() {
    let rows = vec![row("x", 5.0, 1), row("y", 5.0, 9), row("z", 9.0, 0)];
    let top: Vec<_> = top_n(rows, SortBy::Cpu, 3).into_iter().map(|r| r.key).collect();
    assert_eq!(top, ["z", "y", "x"]);
}

#[test]
fn protected_is_case_insensitive() {
    assert!(is_protected("CSRSS.EXE"));
    assert!(is_protected("PixelPerch.exe"));
    assert!(is_protected("Memory Compression"));
    assert!(!is_protected("chrome.exe"));
}

#[test]
fn gpu_percent_takes_the_busiest_engine_type() {
    let inst = [
        ("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_string(), 20.0),
        ("pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_string(), 15.0),
        ("pid_3_luid_0x0_0x1_phys_0_eng_5_engtype_VideoDecode".to_string(), 30.0),
    ];
    assert_eq!(gpu_percent(&inst), Some(35.0));
    assert_eq!(gpu_percent(&[]), None);
}

#[test]
fn luid_busy_reads_engine_instances_for_that_adapter() {
    let inst = [
        ("pid_1_luid_0x00000000_0x0000D5A1_phys_0_eng_0_engtype_3D".to_string(), 0.0),
        ("pid_2_luid_0x00000000_0x00011ABC_phys_0_eng_0_engtype_3D".to_string(), 4.0),
    ];
    assert!(!luid_busy(&inst, 0xD5A1));
    assert!(luid_busy(&inst, 0x11ABC));
}

#[test]
fn missing_engine_names_do_not_report_zero_usage() {
    assert_eq!(gpu_percent(&[("_Total".into(), 18.0), ("x_engtype_".into(), 5.0)]), None);
    assert_eq!(gpu_percent(&[("x_engtype_3D".into(), 0.0)]), Some(0.0));
}

#[test]
fn one_bad_reading_does_not_hide_the_other_processes() {
    let name = "x_engtype_3D".to_string();
    for bad in [-10.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(gpu_percent(&[(name.clone(), bad)]), None);
        assert_eq!(gpu_percent(&[(name.clone(), bad), (name.clone(), 24.0)]), Some(24.0));
    }
}

#[test]
fn the_high_half_of_an_adapter_id_is_not_its_low_half() {
    let inst = [("pid_1_luid_0x000000AB_0x00000012_phys_0_eng_0_engtype_3D".into(), 5.0)];
    assert!(!luid_busy(&inst, 0xab));
    assert!(luid_busy(&inst, 0x12));
    assert!(luid_busy(&[("pid_1_luid_0x0_0Xab_phys_0_eng_0_engtype_3D".into(), 1.0)], 0xab));
}

#[test]
fn only_a_live_engine_can_mark_an_adapter_busy() {
    let name = "pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D";
    for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(!luid_busy(&[(name.into(), value)], 1));
    }
    assert!(!luid_busy(&[("pid_2_luid_0x0_0x1_phys_0".into(), 12.0)], 1));
}

#[test]
fn two_graphics_cards_do_not_share_a_three_d_counter() {
    let samples = [
        ("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D".into(), 40.0),
        ("pid_2_luid_0x0_0x2_phys_0_eng_0_engtype_3D".into(), 35.0),
        ("pid_3_luid_0x0_0x1_phys_0_eng_0_engtype_3D".into(), 10.0),
    ];
    assert_eq!(gpu_percent(&samples), Some(50.0));
}

#[test]
fn separate_engines_of_the_same_kind_can_work_in_parallel() {
    let samples = [
        ("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_Copy".into(), 30.0),
        ("pid_2_luid_0x0_0x1_phys_0_eng_1_engtype_Copy".into(), 50.0),
        ("pid_3_luid_0x0_0x1_phys_1_eng_1_engtype_Copy".into(), 40.0),
    ];
    assert_eq!(gpu_percent(&samples), Some(50.0));
}

#[test]
fn a_busy_sample_cannot_leak_into_the_next_reading() {
    let name = |pid| format!("pid_{pid}_luid_0x0_0x1_phys_0_eng_2_engtype_3D");
    assert_eq!(gpu_percent(&[(name(1), 70.0), (name(2), 45.0)]), Some(100.0));
    assert_eq!(gpu_percent(&[(name(1), 0.0)]), Some(0.0));
    assert_eq!(gpu_percent(&[]), None);
}
