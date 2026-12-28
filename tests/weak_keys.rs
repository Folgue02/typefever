use std::collections::BTreeMap;

use typefever::history::RaceRecord;
use typefever::race::Race;
use typefever::weak_keys::{self, Trend, MIN_SEEN, RECENT, TOP, WINDOW};

fn rec(keys: &[(char, u32, u32)]) -> RaceRecord {
    RaceRecord {
        timestamp: 1,
        passage: 0,
        wpm: 80.0,
        accuracy: 0.95,
        seconds: 30.0,
        mode: "classic".into(),
        place: None,
        keys: keys.iter().map(|&(c, seen, missed)| (c, [seen, missed])).collect(),
    }
}

#[test]
fn ranks_by_miss_rate_and_keeps_the_top() {
    // 12 keys, each seen 100 times, key i missed i+1 times.
    let keys: Vec<(char, u32, u32)> = "abcdefghijkl".chars().enumerate().map(|(i, c)| (c, 100, i as u32 + 1)).collect();
    let w = weak_keys::weak_keys(&[rec(&keys)]);
    assert_eq!(w.len(), TOP);
    let order: String = w.iter().map(|k| k.key).collect();
    assert_eq!(order, "lkjihgfe");
    assert!((w[0].rate - 0.12).abs() < 1e-9);
}

#[test]
fn needs_enough_occurrences_and_a_miss() {
    let w = weak_keys::weak_keys(&[rec(&[('q', MIN_SEEN - 1, 10), ('z', MIN_SEEN, 1), ('e', 500, 0)])]);
    let keys: Vec<char> = w.iter().map(|k| k.key).collect();
    assert_eq!(keys, vec!['z']);
}

#[test]
fn counts_across_races_toward_the_minimum() {
    let races: Vec<RaceRecord> = (0..4).map(|_| rec(&[('x', 5, 1)])).collect();
    let w = weak_keys::weak_keys(&races);
    assert_eq!(w.len(), 1);
    assert_eq!((w[0].seen, w[0].missed), (20, 4));
}

#[test]
fn upper_and_lower_case_are_one_key() {
    let w = weak_keys::weak_keys(&[rec(&[('t', 15, 1), ('T', 10, 4)])]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].key, 't');
    assert_eq!((w[0].seen, w[0].missed), (25, 5));
}

#[test]
fn space_is_labelled() {
    assert_eq!(weak_keys::label(' '), "space");
    assert_eq!(weak_keys::label('a'), "a");
}

#[test]
fn only_the_latest_window_counts() {
    // An old race where 'a' was terrible, then WINDOW clean races.
    let mut races = vec![rec(&[('a', 100, 90)])];
    races.extend((0..WINDOW).map(|_| rec(&[('a', 10, 0)])));
    assert!(weak_keys::weak_keys(&races).is_empty());
}

#[test]
fn trend_compares_the_latest_races_with_the_ones_before() {
    let before = WINDOW - RECENT;
    let mut races: Vec<RaceRecord> = (0..before).map(|_| rec(&[('a', 10, 2), ('b', 10, 1), ('c', 10, 1)])).collect();
    races.extend((0..RECENT).map(|_| rec(&[('a', 10, 1), ('b', 10, 2), ('c', 10, 1)])));
    let w = weak_keys::weak_keys(&races);
    let trend = |c: char| w.iter().find(|k| k.key == c).unwrap().trend;
    assert_eq!(trend('a'), Trend::Better);
    assert_eq!(trend('b'), Trend::Worse);
    assert_eq!(trend('c'), Trend::Same);
    let a = w.iter().find(|k| k.key == 'a').unwrap();
    assert!((a.recent.unwrap() - 0.1).abs() < 1e-9);
    assert!((a.before.unwrap() - 0.2).abs() < 1e-9);
}

#[test]
fn no_trend_without_older_races() {
    let races: Vec<RaceRecord> = (0..3).map(|_| rec(&[('a', 10, 2)])).collect();
    let w = weak_keys::weak_keys(&races);
    assert_eq!(w[0].trend, Trend::Unknown);
}

#[test]
fn records_without_key_counts_still_load() {
    let old = r#"[{"timestamp":5,"passage":1,"wpm":70.0,"accuracy":0.9,"seconds":20.0,"mode":"classic"}]"#;
    let records: Vec<RaceRecord> = serde_json::from_str(old).unwrap();
    assert!(records[0].keys.is_empty());
    assert!(weak_keys::weak_keys(&records).is_empty());
    // And an empty map isn't written out.
    assert!(!serde_json::to_string(&records[0]).unwrap().contains("keys"));
}

#[test]
fn key_counts_round_trip() {
    let r = rec(&[(' ', 30, 2), ('a', 20, 1)]);
    let json = serde_json::to_string(&r).unwrap();
    let back: RaceRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(back.keys, r.keys);
}

#[test]
fn a_race_counts_each_key_and_its_misses() {
    let mut race = Race::new("abca");
    let mut t = 0.0;
    for c in ['a', 'x'] {
        race.type_char(c, t);
        t += 0.1;
    }
    race.backspace(t);
    for c in ['b', 'c', 'a'] {
        t += 0.1;
        race.type_char(c, t);
    }
    let expected: BTreeMap<char, [u32; 2]> = [('a', [2, 0]), ('b', [1, 1]), ('c', [1, 0])].into_iter().collect();
    assert_eq!(race.key_counts(), expected);
}

#[test]
fn an_unfinished_race_counts_only_what_it_reached() {
    let mut race = Race::timed("abcd", 10.0);
    race.type_char('a', 0.0);
    race.type_char('x', 0.1);
    let keys = race.key_counts();
    assert_eq!(keys.get(&'a'), Some(&[1, 0]));
    assert_eq!(keys.get(&'b'), Some(&[1, 1]));
    assert_eq!(keys.get(&'c'), None);
}
