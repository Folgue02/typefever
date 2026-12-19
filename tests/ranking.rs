use typefever::online::Finish;
use typefever::ranking::*;

fn row(id: u64, typed: u32, done: Option<(f32, f32)>, order: Option<usize>) -> Standing {
    Standing {
        id,
        name: id.to_string(),
        you: id == 1,
        typed,
        wpm: 0.0,
        done: done.map(|(wpm, seconds)| Finish { wpm, accuracy: 1.0, seconds, ..Default::default() }),
        gone: false,
        order,
    }
}

fn ids(rows: &[Standing]) -> Vec<u64> {
    rows.iter().map(|r| r.id).collect()
}

#[test]
fn finish_time_beats_message_order() {
    // 2's message arrived first, but 3 finished sooner after "go".
    let mut rows = vec![row(1, 50, None, None), row(2, 300, Some((80.0, 41.0)), Some(0)), row(3, 300, Some((90.0, 39.5)), Some(1))];
    rank(&mut rows, false);
    assert_eq!(ids(&rows), [3, 2, 1]);
}

#[test]
fn timed_races_rank_by_speed() {
    let mut rows = vec![row(1, 200, Some((70.0, 30.0)), Some(0)), row(2, 260, Some((92.0, 30.0)), Some(1)), row(3, 120, None, None)];
    rank(&mut rows, true);
    assert_eq!(ids(&rows), [2, 1, 3]);
}

#[test]
fn unfinished_by_distance() {
    let mut rows = vec![row(1, 40, None, None), row(2, 90, None, None), row(3, 60, None, None)];
    rank(&mut rows, false);
    assert_eq!(ids(&rows), [2, 3, 1]);
}

#[test]
fn ordinals() {
    assert_eq!([1, 2, 3, 4, 11, 12, 13, 21, 22].map(ordinal), ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd"]);
}
