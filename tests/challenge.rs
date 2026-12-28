//! The daily challenge's state, without a server or a screen.

use typefever::backend::asks::{Answer, Ask, Board, BoardEntry, BoardYou, Daily, NoAnswer};
use typefever::backend::types::{RaceKind, RaceReceipt};
use typefever::challenge::{Challenge, Sent, day_label, time_left};

const DAY: u64 = 86_400;

fn daily(day: &str) -> Daily {
    Daily { day: day.into(), mode: "classic".into(), text: "one two".into() }
}

fn entry(place: u32) -> BoardEntry {
    BoardEntry { place, steam_id: "9".into(), display_name: "Ana".into(), avatar_url: None, wpm: 90.0, accuracy: 0.97, race_id: "1".into() }
}

fn receipt(client_race_id: &str, flagged: bool) -> RaceReceipt {
    RaceReceipt { race_id: "7".into(), duplicate: false, flagged, personal_best: false, kind: Some(RaceKind::Daily), client_race_id: client_race_id.into() }
}

#[test]
fn asks_once_while_waiting_and_again_after_the_answers() {
    let mut c = Challenge::default();
    assert_eq!(c.refresh(DAY), [Ask::Daily, Ask::DailyBoard]);
    assert!(c.refresh(DAY).is_empty(), "already asked");
    c.answered(&Ask::Daily, Ok(Answer::Daily(daily("a"))));
    c.answered(&Ask::DailyBoard, Err(NoAnswer::Offline));
    assert_eq!(c.today, Some(daily("a")));
    assert_eq!(c.problem, Some(NoAnswer::Offline));
    assert_eq!(c.refresh(DAY + 5), [Ask::Daily, Ask::DailyBoard]);
    assert!(c.today.is_some(), "the same day keeps what's here meanwhile");
}

#[test]
fn a_new_day_drops_the_old_text_but_not_the_race_under_way() {
    let mut c = Challenge::default();
    c.refresh(DAY);
    c.answered(&Ask::Daily, Ok(Answer::Daily(daily("a"))));
    c.racing = c.today.clone();
    c.sent = Sent::Counted;
    assert!(!c.is_old(2 * DAY - 1));
    assert!(c.is_old(2 * DAY));
    c.refresh(2 * DAY);
    assert_eq!((c.today, c.sent), (None, Sent::Nothing));
    assert_eq!(c.racing, Some(daily("a")));
}

#[test]
fn only_your_latest_run_changes_what_was_sent() {
    let mut c = Challenge::default();
    c.sent = Sent::Sending("mine".into());
    assert!(!c.uploaded(&receipt("other", true)));
    c.refused("other");
    assert_eq!(c.sent, Sent::Sending("mine".into()));
    assert!(c.uploaded(&receipt("mine", false)));
    assert_eq!(c.sent, Sent::Counted);

    // Too late for its day: the server keeps it as a normal race.
    c.sent = Sent::Sending("late".into());
    let late = RaceReceipt { kind: Some(RaceKind::Solo), ..receipt("late", false) };
    assert!(Challenge::was_late(&late) && c.uploaded(&late));
    assert_eq!(c.sent, Sent::Nothing);

    c.sent = Sent::Sending("two".into());
    c.uploaded(&receipt("two", true));
    assert_eq!(c.sent, Sent::Flagged);

    c.sent = Sent::Sending("three".into());
    c.refused("three");
    assert_eq!(c.sent, Sent::Refused);
    c.sent = Sent::Sending("four".into());
    c.lost("three");
    assert_eq!(c.sent, Sent::Sending("four".into()));
    c.lost("four");
    assert_eq!(c.sent, Sent::Lost);
}

#[test]
fn your_row_is_added_only_below_the_ones_shown() {
    let board = |place| Board { entries: vec![entry(1), entry(2)], you: Some(BoardYou { place, wpm: 80.0 }) };
    let mut c = Challenge::default();
    assert!(c.you_below().is_none());
    c.board = Some(board(2));
    assert!(c.you_below().is_none());
    c.board = Some(board(3));
    assert_eq!(c.you_below().map(|y| y.place), Some(3));
}

#[test]
fn time_left_counts_to_midnight_utc() {
    assert_eq!(time_left(DAY), "24 h");
    assert_eq!(time_left(DAY + 1), "24 h");
    assert_eq!(time_left(2 * DAY - 5 * 3600 - 12 * 60), "5 h 12 min");
    assert_eq!(time_left(2 * DAY - 1), "1 min");
}

#[test]
fn day_labels() {
    assert_eq!(day_label("2026-12-28"), "Dec 28");
    assert_eq!(day_label("2027-01-05"), "Jan 5");
    assert_eq!(day_label("soon"), "soon");
    assert_eq!(day_label("2026-13-01"), "2026-13-01");
}
