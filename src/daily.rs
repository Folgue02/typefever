//! Day streaks and the daily goal: a reason to play today.
//!
//! Pure functions over the race history. "Now" and the local time zone's
//! offset from UTC are passed in, so the tests don't depend on the clock;
//! the app passes [`now`] and [`local_offset`].

use crate::history::RaceRecord;

const DAY: i64 = 86_400;

/// Daily goal bounds and default, in races per day.
pub const GOAL_MIN: u8 = 1;
pub const GOAL_MAX: u8 = 10;
pub const GOAL_DEFAULT: u8 = 3;

/// Local calendar day number of a unix time (days since 1970-01-01, local).
pub fn day_of(timestamp: u64, offset: i64) -> i64 {
    (timestamp as i64 + offset).div_euclid(DAY)
}

/// Days with at least one race, sorted, each once.
pub fn race_days(records: &[RaceRecord], offset: i64) -> Vec<i64> {
    let mut days: Vec<i64> = records.iter().map(|r| day_of(r.timestamp, offset)).collect();
    days.sort_unstable();
    days.dedup();
    days
}

/// Longest run of consecutive days with at least one race.
pub fn longest_streak(records: &[RaceRecord], offset: i64) -> usize {
    let days = race_days(records, offset);
    let (mut best, mut run) = (0, 0);
    for (i, d) in days.iter().enumerate() {
        run = if i > 0 && *d == days[i - 1] + 1 { run + 1 } else { 1 };
        best = best.max(run);
    }
    best
}

/// Where today stands: races so far, the goal and the streak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Today {
    /// Races finished today.
    pub races: usize,
    /// Races per day to meet the goal.
    pub goal: usize,
    /// Consecutive days with a race, ending today, or yesterday while today
    /// has no race yet (the streak is still alive until midnight).
    pub streak: usize,
}

/// What the home screen says about today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// No streak to keep: "Race today to start a streak".
    Start,
    /// Raced yesterday, not yet today: the streak ends at midnight.
    Keep { streak: usize },
    /// Raced today, goal not met yet.
    Going { streak: usize, races: usize, goal: usize },
    /// Goal met today.
    Done { streak: usize },
}

impl Today {
    pub fn goal_met(&self) -> bool {
        self.races >= self.goal
    }

    pub fn status(&self) -> Status {
        match (self.races, self.streak) {
            (0, 0) => Status::Start,
            (0, streak) => Status::Keep { streak },
            _ if self.goal_met() => Status::Done { streak: self.streak },
            (races, streak) => Status::Going { streak, races, goal: self.goal },
        }
    }
}

/// Today's races, goal and streak, `now` and `offset` as in [`day_of`].
pub fn today(records: &[RaceRecord], goal: u8, now: u64, offset: i64) -> Today {
    let today = day_of(now, offset);
    let days = race_days(records, offset);
    let races = records.iter().filter(|r| day_of(r.timestamp, offset) == today).count();
    // Count back from today, or from yesterday when today has no race yet.
    let end = if races > 0 { today } else { today - 1 };
    let mut day = end;
    let mut streak = 0;
    for &d in days.iter().rev().skip_while(|&&d| d > end) {
        if d != day {
            break;
        }
        streak += 1;
        day -= 1;
    }
    Today { races, goal: goal.clamp(GOAL_MIN, GOAL_MAX) as usize, streak }
}

/// The streak, if the last race (the one just finished) is the one that met
/// today's goal. Later races the same day don't count: it's a moment.
pub fn goal_just_met(records: &[RaceRecord], goal: u8, now: u64, offset: i64) -> Option<usize> {
    let last = records.last()?;
    let t = today(records, goal, now, offset);
    (day_of(last.timestamp, offset) == day_of(now, offset) && t.races == t.goal).then_some(t.streak)
}

/// "1 race" / "3 races".
pub fn races_label(n: usize) -> String {
    if n == 1 { "1 race".into() } else { format!("{n} races") }
}

/// The current unix time in seconds.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Seconds the local time zone is ahead of UTC at `at` (daylight saving
/// included). UTC where the platform can't say.
#[cfg(unix)]
pub fn local_offset(at: u64) -> i64 {
    let t = at as libc::time_t;
    // SAFETY: localtime_r only writes into `tm`, which we own.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if ok { tm.tm_gmtoff as i64 } else { 0 }
}

#[cfg(not(unix))]
pub fn local_offset(_at: u64) -> i64 {
    0
}
