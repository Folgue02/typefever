use typefever::replay::*;
use std::collections::BTreeSet;
use typefever::history::History;
use typefever::race::Race;
use typefever::history::RaceRecord;

fn rec(ts: u64, wpm: f64, mode: &str) -> RaceRecord {
    RaceRecord { timestamp: ts, passage: 0, wpm, accuracy: 1.0, seconds: 10.0, mode: mode.into(), place: None, keys: Default::default() }
}

#[test]
fn keeps_latest_and_each_modes_best() {
    let mut h = History::default();
    h.records.push(rec(1, 150.0, "classic"));
    h.records.push(rec(2, 40.0, "sprint30"));
    for i in 0..KEEP_LATEST as u64 {
        h.records.push(rec(100 + i, 60.0, "classic"));
    }
    let have: BTreeSet<u64> = h.records.iter().map(|r| r.timestamp).collect();
    let keep = keep_set(&h, &have);
    assert!(keep.contains(&1), "best classic kept");
    assert!(keep.contains(&2), "best sprint kept");
    assert_eq!(keep.len(), KEEP_LATEST + 2);
}

#[test]
fn playhead_matches_a_full_run_and_can_go_back() {
    let mut race = Race::new("hi there");
    let mut t = 5.0;
    for c in "hi there".chars() {
        race.type_char(c, t);
        t += 0.2;
    }
    let r = race.result().unwrap();
    let replay = Replay {
        version: VERSION,
        timestamp: 1,
        mode: "classic".into(),
        name: "me".into(),
        text: "hi there".into(),
        time_limit: None,
        wpm: r.wpm,
        accuracy: r.accuracy,
        seconds: r.seconds,
        inputs: r.inputs,
    };
    let mut p = Playhead::new(&replay);
    p.seek(&replay, 0.5);
    assert_eq!(p.race.typed_len(), 3);
    p.seek(&replay, 10.0);
    assert!(p.race.is_finished());
    p.seek(&replay, 0.1);
    assert_eq!(p.race.typed_len(), 1);
}

#[test]
fn timed_replays_have_a_speed_curve() {
    let mut replay = demo("the quick brown fox jumps over the lazy dog and keeps on running far away", "me", 80.0);
    // A 5 second sprint whose first key came late.
    replay.time_limit = Some(5.0);
    replay.seconds = 5.0;
    let late = 700;
    replay.inputs = replay.inputs.iter().map(|i| typefever::race::Input(i.0 + late, i.1)).filter(|i| i.0 < 5000 + late).collect();
    let (samples, _) = replay.analyse();
    assert!(samples.len() >= 4, "got {} samples", samples.len());
}
