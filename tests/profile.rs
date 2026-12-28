use typefever::profile::*;
use typefever::history::{History, MATCH_MODE, RaceRecord};

fn rec(day: u64, wpm: f64, mode: &str) -> RaceRecord {
    RaceRecord { timestamp: day * 86_400 + 100, passage: 0, wpm, accuracy: 0.97, seconds: 30.0, mode: mode.into(), place: None, keys: Default::default() }
}

#[test]
fn streak_counts_consecutive_days() {
    let rs = vec![rec(1, 50.0, "classic"), rec(2, 50.0, "classic"), rec(2, 60.0, "classic"), rec(3, 50.0, "classic"), rec(5, 50.0, "classic")];
    assert_eq!(longest_streak(&rs), 3);
}

#[test]
fn training_earns_no_points_and_stays_out_of_overall() {
    let mut h = History::default();
    h.records = vec![rec(1, 60.0, "classic"), rec(1, 200.0, "practice")];
    let p = Profile::from_history("me", &h);
    assert_eq!(points(&h.records[1]), 0);
    assert_eq!(p.overall.races, 1);
    assert_eq!(p.overall.best_wpm, 60.0);
    assert_eq!(p.modes.len(), 2);
    assert_eq!(p.recent[0].number, 2);
}

#[test]
fn custom_rounds_show_up_in_stats() {
    // A player who only played custom matches still has numbers.
    let mut h = History::default();
    h.records = vec![rec(1, 70.0, MATCH_MODE), rec(1, 80.0, MATCH_MODE)];
    let p = Profile::from_history("me", &h);
    assert_eq!(p.overall.races, 2);
    assert_eq!(p.stats(MATCH_MODE).map(|s| s.races), Some(2));
    assert!(points(&h.records[0]) > 0, "match rounds earn points");
}

#[test]
fn every_race_is_listed_but_only_the_latest_are_sent() {
    let mut h = History::default();
    h.records = (0..120).map(|i| rec(i, 70.0, "classic")).collect();
    let p = Profile::from_history("me", &h);
    assert_eq!(p.recent.len(), 120);
    assert_eq!((p.recent[0].number, p.recent[119].number), (120, 1));
    let sent = p.for_sending();
    assert_eq!((sent.recent.len(), sent.recent[0].number), (RECENT, 120));
    assert_eq!(sent.overall.races, 120);
}
