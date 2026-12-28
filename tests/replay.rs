use typefever::replay::*;
use typefever::history::History;
use typefever::race::Race;
use typefever::history::RaceRecord;

fn rec(ts: u64, wpm: f64, mode: &str) -> RaceRecord {
    RaceRecord { timestamp: ts, wpm, accuracy: 1.0, seconds: 10.0, mode: mode.into(), ..Default::default() }
}

#[test]
fn a_replay_is_here_or_on_the_server() {
    let mut h = History::default();
    h.push(rec(1, 150.0, "match"));
    h.push(rec(2, 90.0, "classic"));
    h.push(rec(3, 120.0, "sprint30"));
    h.push(rec(4, 140.0, "classic"));
    let mut store = ReplayStore::default();
    store.on_server(1, "11".into());
    store.on_server(3, "13".into());
    store.add(Replay { timestamp: 2, ..demo("some text that is long enough to have a mistake", "me", 90.0) });
    assert!(store.has(2) && store.has(3) && !store.has(4));
    assert_eq!(store.best(&h), Some(3), "no replay for 4, and match rounds aren't ghosts");

    assert!(store.get(3).is_none());
    assert_eq!(store.arrived("99", None), None, "someone else's");
    assert_eq!(store.arrived("13", None), Some(3));
    assert!(store.failed(3) && store.has(3));
    let theirs = demo("some text that is long enough to have a mistake", "me", 120.0);
    assert_eq!(store.arrived("13", Some(Replay { timestamp: 999, ..theirs })), Some(3));
    assert_eq!(store.get(3).map(|r| r.timestamp), Some(3));
    assert!(!store.failed(3));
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
