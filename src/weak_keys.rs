//! Weak keys: the keys you miss most, worked out from the per-key counts
//! saved with each race (`RaceRecord::keys`). Pure data, no UI: the stats
//! page draws it (`stats_screen::weak_keys`).

use std::collections::BTreeMap;

use crate::history::RaceRecord;

/// Races looked at: the latest this many.
pub const WINDOW: usize = 50;
/// The newest races, for the trend: these against the rest of the window.
pub const RECENT: usize = 10;
/// A key needs to have come up this often in the window to be ranked.
pub const MIN_SEEN: u32 = 20;
/// Keys shown.
pub const TOP: usize = 8;
/// A side of the trend needs this many occurrences to say anything.
const TREND_MIN: u32 = 5;
/// Miss rates closer than this (as a share, 0..1) are "about the same".
const TREND_EVEN: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    /// Missed less in the latest races.
    Better,
    /// Missed more in the latest races.
    Worse,
    Same,
    /// Too few occurrences on one side to tell.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeakKey {
    /// The key, lowercase.
    pub key: char,
    /// Times it came up in the window.
    pub seen: u32,
    pub missed: u32,
    /// Miss rate over the window, 0..1.
    pub rate: f64,
    /// Miss rate over the latest `RECENT` races, if it came up there.
    pub recent: Option<f64>,
    /// Miss rate over the races before those, if it came up there.
    pub before: Option<f64>,
    pub trend: Trend,
}

/// Upper and lower case are the same key.
pub fn fold(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// How a key is written on its cap: "space" for the space bar.
pub fn label(c: char) -> String {
    match c {
        ' ' => "space".into(),
        '\t' => "tab".into(),
        '\n' => "enter".into(),
        c => c.to_string(),
    }
}

/// Adds a record's counts into `into`, case folded.
fn add(into: &mut BTreeMap<char, [u32; 2]>, records: &[RaceRecord]) {
    for r in records {
        for (&c, &[seen, missed]) in &r.keys {
            let e = into.entry(fold(c)).or_default();
            e[0] += seen;
            e[1] += missed.min(seen);
        }
    }
}

fn rate(counts: Option<&[u32; 2]>) -> Option<f64> {
    counts.filter(|c| c[0] >= TREND_MIN).map(|c| f64::from(c[1]) / f64::from(c[0]))
}

/// The keys missed most often over the latest `WINDOW` races (`records` is
/// oldest first, as in the history): at most `TOP`, worst first, each seen at
/// least `MIN_SEEN` times and missed at least once.
pub fn weak_keys(records: &[RaceRecord]) -> Vec<WeakKey> {
    let window = &records[records.len().saturating_sub(WINDOW)..];
    let split = window.len().saturating_sub(RECENT);
    let (older, newer) = window.split_at(split);
    let (mut all, mut old, mut new) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    add(&mut all, window);
    add(&mut old, older);
    add(&mut new, newer);
    let mut keys: Vec<WeakKey> = all
        .into_iter()
        .filter(|(_, [seen, missed])| *seen >= MIN_SEEN && *missed > 0)
        .map(|(key, [seen, missed])| {
            let (recent, before) = (rate(new.get(&key)), rate(old.get(&key)));
            let trend = match (recent, before) {
                (Some(r), Some(b)) if (r - b).abs() < TREND_EVEN => Trend::Same,
                (Some(r), Some(b)) if r < b => Trend::Better,
                (Some(_), Some(_)) => Trend::Worse,
                _ => Trend::Unknown,
            };
            WeakKey { key, seen, missed, rate: f64::from(missed) / f64::from(seen), recent, before, trend }
        })
        .collect();
    // Worst first; on a tie, the one missed more often, then by key.
    keys.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(b.missed.cmp(&a.missed)).then(a.key.cmp(&b.key)));
    keys.truncate(TOP);
    keys
}
