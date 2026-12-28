use typefever::daily::*;
use typefever::history::RaceRecord;
use typefever::settings::Settings;

const DAY: u64 = 86_400;
/// 2026-12-27 00:00 UTC.
const TODAY: u64 = 20_814 * DAY;
const NOON: u64 = TODAY + 12 * 3600;

fn at(timestamp: u64) -> RaceRecord {
    RaceRecord { timestamp, passage: 0, wpm: 60.0, accuracy: 0.97, seconds: 30.0, mode: "classic".into(), place: None, keys: Default::default() }
}

/// One race at noon on each of these days before today (0 = today).
fn days_ago(days: &[u64]) -> Vec<RaceRecord> {
    let mut rs: Vec<RaceRecord> = days.iter().map(|d| at(NOON - d * DAY)).collect();
    rs.sort_by_key(|r| r.timestamp);
    rs
}

#[test]
fn no_races_starts_nothing() {
    let t = today(&[], 3, NOON, 0);
    assert_eq!(t, Today { races: 0, goal: 3, streak: 0 });
    assert_eq!(t.status(), Status::Start);
}

#[test]
fn streak_counts_back_from_today() {
    let rs = days_ago(&[5, 3, 2, 1, 0]);
    let t = today(&rs, 3, NOON + 3600, 0);
    assert_eq!(t.streak, 4);
    assert_eq!(t.races, 1);
    assert_eq!(t.status(), Status::Going { streak: 4, races: 1, goal: 3 });
}

#[test]
fn yesterdays_streak_is_still_alive() {
    let rs = days_ago(&[3, 2, 1]);
    let t = today(&rs, 3, NOON, 0);
    assert_eq!(t.streak, 3);
    assert_eq!(t.status(), Status::Keep { streak: 3 });
}

#[test]
fn a_missed_day_breaks_the_streak() {
    let rs = days_ago(&[4, 3, 2]);
    let t = today(&rs, 3, NOON, 0);
    assert_eq!(t.streak, 0);
    assert_eq!(t.status(), Status::Start);
}

#[test]
fn goal_met_is_done() {
    let mut rs = days_ago(&[1]);
    rs.extend([at(NOON), at(NOON + 60), at(NOON + 120)]);
    let t = today(&rs, 3, NOON + 200, 0);
    assert_eq!(t.races, 3);
    assert!(t.goal_met());
    assert_eq!(t.status(), Status::Done { streak: 2 });
}

#[test]
fn goal_just_met_only_on_the_race_that_meets_it() {
    let mut rs = days_ago(&[2, 1]);
    rs.extend([at(NOON), at(NOON + 60)]);
    assert_eq!(goal_just_met(&rs, 3, NOON + 70, 0), None);
    rs.push(at(NOON + 120));
    assert_eq!(goal_just_met(&rs, 3, NOON + 130, 0), Some(3));
    rs.push(at(NOON + 180));
    assert_eq!(goal_just_met(&rs, 3, NOON + 190, 0), None, "already met earlier today");
    // A goal of one is met by the first race of the day.
    assert_eq!(goal_just_met(&days_ago(&[0]), 1, NOON, 0), Some(1));
    assert_eq!(goal_just_met(&[], 1, NOON, 0), None);
}

#[test]
fn days_follow_the_local_time_zone() {
    // 23:30 UTC yesterday is already today at UTC+1.
    let late = at(TODAY - 1800);
    assert_eq!(today(std::slice::from_ref(&late), 3, NOON, 0).races, 0);
    assert_eq!(today(std::slice::from_ref(&late), 3, NOON, 3600).races, 1);
    // 00:30 UTC today is still yesterday at UTC-5.
    let early = at(TODAY + 1800);
    let t = today(&[early], 3, NOON, -5 * 3600);
    assert_eq!((t.races, t.streak), (0, 1));
}

#[test]
fn goal_is_clamped() {
    assert_eq!(today(&[], 0, NOON, 0).goal, 1);
    assert_eq!(today(&[], 50, NOON, 0).goal, 10);
}

#[test]
fn longest_streak_uses_local_days() {
    let rs = days_ago(&[9, 8, 7, 4, 3, 1, 0]);
    assert_eq!(longest_streak(&rs, 0), 3);
    assert_eq!(longest_streak(&[], 0), 0);
}

#[test]
fn old_settings_get_the_default_goal() {
    let s: Settings = serde_json::from_str(r#"{"ui_scale": 1.7}"#).unwrap();
    assert_eq!(s.daily_goal, GOAL_DEFAULT);
    assert_eq!(Settings::default().daily_goal, 3);
}

#[test]
fn labels() {
    assert_eq!(races_label(1), "1 race");
    assert_eq!(races_label(3), "3 races");
}
