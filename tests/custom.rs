use typefever::custom::*;

#[test]
fn new_players_balance_teams() {
    let s = Setup { teams: vec![(1, 0), (2, 0)], ..Setup::default() };
    assert_eq!(s.teams_for(&[1, 2, 3, 4]), vec![(1, 0), (2, 0), (3, 1), (4, 1)]);
    // Placed players who left are ignored.
    assert_eq!(s.teams_for(&[2, 5]), vec![(2, 0), (5, 1)]);
}

#[test]
fn placing_keeps_the_others() {
    let mut s = Setup::default();
    s.place(&[1, 2, 3], 3, 0);
    assert_eq!(s.teams_for(&[1, 2, 3]), vec![(1, 0), (2, 1), (3, 0)]);
    assert_eq!(s.teams_for(&[1, 2, 3, 4]), vec![(1, 0), (2, 1), (3, 0), (4, 1)]);
}

#[test]
fn shuffle_is_even() {
    let mut s = Setup::default();
    s.shuffle(&[1, 2, 3, 4, 5], 99);
    let a = s.teams.iter().filter(|(_, t)| *t == 0).count();
    assert!(a == 2 || a == 3);
    assert_eq!(s.teams.len(), 5);
}

#[test]
fn rounds_go_to_the_higher_average() {
    let teams = [(1, 0), (2, 0), (3, 1)];
    let r = RoundResult::new(1, &teams, vec![(1, 100.0), (2, 60.0), (3, 90.0)]);
    assert_eq!(r.avg, [80.0, 90.0]);
    assert_eq!(r.winner, Some(1));
    // An empty team averages 0.
    let r = RoundResult::new(1, &teams, vec![(1, 50.0)]);
    assert_eq!(r.winner, Some(0));
}

fn played(rounds: u8, avgs: &[[f32; 2]]) -> Match {
    let teams = vec![(1, 0), (2, 1)];
    let mut m = Match { id: 1, mode: "classic".into(), rounds, teams: teams.clone(), results: Vec::new(), ended: false, play_all: false, grace: GRACE };
    for (i, a) in avgs.iter().enumerate() {
        m.results.push(RoundResult::new(i as u8 + 1, &teams, vec![(1, a[0]), (2, a[1])]));
    }
    m
}

#[test]
fn best_of_stops_early() {
    let m = played(3, &[[90.0, 80.0]]);
    assert!(!m.is_over());
    assert_eq!(m.next_round(), Some(2));
    let m = played(3, &[[90.0, 80.0], [95.0, 70.0]]);
    assert!(m.is_over());
    assert_eq!(m.winner(), Some(0));
    assert_eq!(m.next_round(), None);
}

#[test]
fn drawn_rounds_fall_back_to_totals() {
    let m = played(1, &[[80.0, 80.0]]);
    assert!(m.is_over());
    assert_eq!(m.winner(), None);
    let m = played(3, &[[90.0, 80.0], [70.0, 85.0], [60.0, 60.0]]);
    assert_eq!(m.score(), [1, 1]);
    assert_eq!(m.winner(), Some(1));
}

#[test]
fn round_end_after_first_finish() {
    assert_eq!(round_end(10.0, Some(40.0), 50), 100.0);
    assert_eq!(round_end(10.0, Some(40.0), 20), 70.0);
    assert_eq!(round_end(10.0, None, 50), 310.0);
    assert_eq!(round_end(10.0, Some(290.0), 50), 310.0);
}

#[test]
fn ended_match_is_over_and_starts_no_round() {
    let mut m = played(5, &[[80.0, 70.0]]);
    assert!(!m.is_over());
    m.ended = true;
    assert!(m.is_over());
    assert_eq!(m.next_round(), None);
}

#[test]
fn play_all_keeps_going_once_decided() {
    let mut m = played(3, &[[90.0, 80.0], [90.0, 80.0]]);
    assert!(m.is_over());
    m.play_all = true;
    assert!(!m.is_over());
    assert_eq!(m.next_round(), Some(3));
}

#[test]
fn old_setups_get_defaults() {
    let s: Setup = serde_json::from_str(r#"{"mode":"classic","rounds":5,"teams":[]}"#).unwrap();
    assert_eq!((s.rounds, s.play_all, s.grace), (5, false, GRACE));
}
