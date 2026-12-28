//! Your races, as the server gives them.

use typefever::backend::types::StoredRace;
use typefever::history::{History, MATCH_MODE, RaceRecord};

fn rec(id: &str, timestamp: u64) -> RaceRecord {
    RaceRecord { id: id.into(), timestamp, wpm: 80.0, ..Default::default() }
}

#[test]
fn a_stored_race_becomes_a_record() {
    let read = |json: &str| serde_json::from_str::<StoredRace>(json).unwrap().into_record();
    let r = read(r#"{"raceId":7,"clientRaceId":"a-b","kind":"squad","mode":"classic","finishedAt":1766800000,"passage":12,
        "wpm":91.2,"accuracy":0.971,"seconds":30.0,"cut":false,"place":2,"racers":5,"keys":{"a":[12,1]," ":[30,0]}}"#);
    assert_eq!((r.id.as_str(), r.sent, r.timestamp, r.passage, r.place), ("a-b", true, 1_766_800_000, Some(12), Some((2, 5))));
    assert_eq!((r.mode.as_str(), r.keys[&'a'], r.keys[&' ']), ("classic", [12, 1], [30, 0]));

    // What isn't known is null or left out, and new kinds don't break the list.
    let short = |kind: &str| read(&format!(r#"{{"raceId":"8","clientRaceId":"c","kind":"{kind}","mode":"words","finishedAt":5,"passage":null,"wpm":1,"accuracy":1,"seconds":1}}"#));
    assert_eq!((short("solo").mode.as_str(), short("solo").passage, short("solo").place), ("words", None, None));
    assert_eq!(short("match").mode, MATCH_MODE);
    assert_eq!(short("ghost").mode, "ghost");
    assert_eq!(short("festival").mode, "words");
}

#[test]
fn merging_keeps_this_sessions_races() {
    let mut h = History::default();
    h.push(rec("sent", 100));
    h.push(RaceRecord { place: Some((1, 3)), ..rec("lost", 200) });
    let server = |id: &str, timestamp| RaceRecord { sent: true, ..rec(id, timestamp) };
    // The server's clock differs a little for the one that's here too.
    h.merge(vec![server("old", 50), server("older-twin", 50), server("sent", 103)]);
    let got: Vec<_> = h.records.iter().map(|r| (r.id.as_str(), r.timestamp, r.sent)).collect();
    assert_eq!(got, [("old", 50, true), ("older-twin", 51, true), ("sent", 100, true), ("lost", 200, false)]);
    assert_eq!(h.find("lost").unwrap().place, Some((1, 3)));
    // Connecting again changes nothing.
    h.merge(vec![server("old", 50), server("older-twin", 50), server("sent", 103)]);
    assert_eq!(h.records.len(), 4);
}
