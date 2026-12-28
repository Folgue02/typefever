//! Saving never loses a file.

use std::path::PathBuf;

use typefever::history::{History, RaceRecord};
use typefever::store::{self, Loaded};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("typefever-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn save_keeps_the_previous_file_as_backup() {
    let dir = scratch("backup");
    let p = dir.join("a.json");
    store::save(&p, &vec![1, 2]).unwrap();
    store::save(&p, &vec![1, 2, 3]).unwrap();
    assert_eq!(store::load::<Vec<i32>>(&p), Loaded::Ok(vec![1, 2, 3]));
    assert_eq!(std::fs::read_to_string(store::backup_path(&p)).unwrap().split_whitespace().collect::<String>(), "[1,2]");
}

#[test]
fn a_damaged_file_falls_back_to_the_backup() {
    let dir = scratch("fallback");
    let p = dir.join("a.json");
    store::save(&p, &vec![7]).unwrap();
    store::save(&p, &vec![7, 8]).unwrap();
    std::fs::write(&p, "[7, 8").unwrap();
    assert_eq!(store::load::<Vec<i32>>(&p), Loaded::FromBackup(vec![7]));
}

#[test]
fn a_damaged_file_with_no_backup_is_moved_aside_not_overwritten() {
    let dir = scratch("aside");
    let p = dir.join("history.json");
    std::fs::write(&p, "{ not json").unwrap();
    let mut h = History::load_from(p.clone());
    assert!(h.records.is_empty());
    assert!(h.take_notice().is_some());
    assert!(h.take_notice().is_none(), "said once");
    let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().into_string().unwrap()).filter(|n| n.contains("damaged")).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read_to_string(dir.join(&kept[0])).unwrap(), "{ not json");
    h.push(RaceRecord { timestamp: 1, passage: 0, wpm: 90.0, accuracy: 1.0, seconds: 30.0, mode: "classic".into(), place: None, keys: Default::default() });
    assert_eq!(History::load_from(p).records.len(), 1);
    assert_eq!(std::fs::read_to_string(dir.join(&kept[0])).unwrap(), "{ not json", "the damaged copy survives the next save");
}

#[test]
fn a_damaged_file_never_replaces_a_good_backup() {
    let dir = scratch("nobadbak");
    let p = dir.join("a.json");
    store::save(&p, &vec![1]).unwrap();
    store::save(&p, &vec![1, 2]).unwrap();
    std::fs::write(&p, "garbage").unwrap();
    store::save(&p, &vec![5]).unwrap();
    assert_eq!(store::load::<Vec<i32>>(&store::backup_path(&p)), Loaded::Ok(vec![1]));
}

#[test]
fn a_new_file_never_replaces_another() {
    let dir = std::env::temp_dir().join(format!("typefever-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let first = typefever::store::write_new(&dir, "data", "json", b"1").unwrap();
    let second = typefever::store::write_new(&dir, "data", "json", b"2").unwrap();
    assert_eq!(second.file_name().unwrap(), "data (2).json");
    assert_eq!(std::fs::read(first).unwrap(), b"1");
    assert_eq!(std::fs::read(second).unwrap(), b"2");
    let _ = std::fs::remove_dir_all(&dir);
}
