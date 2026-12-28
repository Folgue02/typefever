use typefever::history::{RaceRecord, MATCH_MODE};
use typefever::profile::BadgeKind;
use typefever::recap::{Gap, Recap};

fn rec(wpm: f64, mode: &str) -> RaceRecord {
    RaceRecord { timestamp: 1_000_000, passage: 0, wpm, accuracy: 0.95, seconds: 30.0, mode: mode.into(), place: None, keys: Default::default() }
}

fn recs(wpms: &[f64]) -> Vec<RaceRecord> {
    wpms.iter().map(|&w| rec(w, "classic")).collect()
}

#[test]
fn a_new_best_counts_per_mode() {
    let mut before = recs(&[70.0, 80.0, 75.0]);
    before.push(rec(95.0, "sprint30"));
    let r = Recap::new(&before, &rec(85.0, "classic"), None);
    assert_eq!(r.beaten_best, Some(80.0));
    assert!(r.is_win());
    assert_eq!(r.headline(), "New personal best");
    assert!(r.detail().contains("5.0 wpm faster") && r.detail().contains("(80)"), "{}", r.detail());
}

#[test]
fn the_first_race_and_a_tie_are_no_new_best() {
    let first = Recap::new(&[], &rec(60.0, "classic"), None);
    assert!(first.first && first.beaten_best.is_none() && !first.is_win());
    assert_eq!(first.headline(), "First Classic race done");
    assert_eq!(Recap::new(&recs(&[60.0]), &rec(60.0, "classic"), None).beaten_best, None);
}

#[test]
fn training_and_custom_matches_set_no_bests() {
    for mode in ["custom", MATCH_MODE] {
        let r = Recap::new(&[rec(50.0, mode)], &rec(90.0, mode), None);
        assert_eq!(r.beaten_best, None, "{mode}");
    }
}

#[test]
fn compares_with_the_last_ten_races() {
    // An old slow race that's no longer part of "usual".
    let mut before = recs(&[10.0]);
    before.extend(recs(&[80.0; 9]));
    before.push(rec(90.0, "classic"));
    let r = Recap::new(&before, &rec(85.0, "classic"), None);
    assert!((r.usual.unwrap().wpm - 81.0).abs() < 1e-9);
    assert_eq!(r.headline(), "4 wpm over your usual");
    assert_eq!(Recap::new(&before, &rec(81.4, "classic"), None).headline(), "Right at your usual speed");
    assert_eq!(Recap::new(&before, &rec(71.0, "classic"), None).headline(), "10 wpm under your usual");
    let mut clean = rec(71.0, "classic");
    clean.accuracy = 0.98;
    assert!(Recap::new(&before, &clean, None).detail().starts_with("Slower but cleaner"));
    assert_eq!(Recap::new(&recs(&[80.0, 80.0]), &rec(70.0, "classic"), None).usual, None);
}

#[test]
fn the_ghost_makes_the_headline() {
    let before = recs(&[80.0; 4]);
    let say = |gap| Recap::new(&before, &rec(70.0, "classic"), Some(gap)).headline();
    assert_eq!(say(Gap::Seconds(2.13)), "You beat the ghost by 2.1 s");
    assert_eq!(say(Gap::Seconds(-0.8)), "The ghost won by 0.8 s");
    assert_eq!(say(Gap::Seconds(0.02)), "Dead heat with the ghost");
    assert_eq!(say(Gap::Wpm(4.0)), "You beat the ghost by 4 wpm");
    let best = Recap::new(&before, &rec(90.0, "classic"), Some(Gap::Seconds(1.0)));
    assert_eq!(best.detail(), "And a new best in Classic, up from 80 wpm");
    assert!(!Recap::new(&before, &rec(70.0, "classic"), Some(Gap::Seconds(-1.0))).is_win());
}

#[test]
fn badges_and_levels_show_once() {
    let r = Recap::new(&recs(&[90.0]), &rec(101.0, "classic"), None);
    assert_eq!(r.badges, [BadgeKind::Century]);
    // 90 wpm for 30 s is 225 XP: level 2 needs 150, level 3 needs 600.
    assert_eq!(r.level_up, None);
    let again = Recap::new(&recs(&[101.0]), &rec(102.0, "classic"), None);
    assert!(again.badges.is_empty());
    assert_eq!(Recap::new(&[], &rec(90.0, "classic"), None).level_up, Some(2));
}
