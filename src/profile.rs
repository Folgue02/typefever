//! A player's profile: everything the stats page shows, worked out from race
//! history. It holds plain data and is serializable, so the same page can
//! show another player's profile (sent over the network) or two side by side.

use serde::{Deserialize, Serialize};

use crate::history::{level_of, History, RaceRecord};
use crate::modes::GameMode;

/// How many of the latest races a profile sent to someone carries.
pub const RECENT: usize = 50;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// Unix time of the first race.
    pub since: Option<u64>,
    pub seconds_typed: f64,
    pub xp: f64,
    /// Every mode together (training left out, like on the per-mode table).
    pub overall: ModeStats,
    /// One entry per mode played, in menu order.
    pub modes: Vec<ModeStats>,
    /// Every race, newest first (the latest few in one from another player).
    pub recent: Vec<RaceRow>,
    pub badges: Vec<Badge>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModeStats {
    /// Mode id ("classic", ...), or "all".
    pub mode: String,
    pub races: usize,
    pub avg_wpm: f64,
    pub best_wpm: f64,
    /// Average of the last 10 races: the "current speed".
    pub recent_wpm: f64,
    /// Average accuracy over all races, 0..1.
    pub accuracy: f64,
    pub points: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceRow {
    /// 1-based race number in the player's history.
    pub number: usize,
    pub mode: String,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub points: u64,
    /// (place, racers) in multiplayer; None in solo races.
    pub place: Option<(u8, u8)>,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BadgeKind {
    Century,
    Flawless,
    Marathon,
    Streak,
    Winner,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Badge {
    pub kind: BadgeKind,
    pub earned: bool,
}

impl BadgeKind {
    pub const ALL: [BadgeKind; 5] = [Self::Century, Self::Flawless, Self::Marathon, Self::Streak, Self::Winner];

    pub fn label(self) -> &'static str {
        match self {
            Self::Century => "100 wpm",
            Self::Flawless => "Flawless",
            Self::Marathon => "100 races",
            Self::Streak => "7-day streak",
            Self::Winner => "Win 10",
        }
    }

    pub fn how(self) -> &'static str {
        match self {
            Self::Century => "Finish a race at 100 wpm or more.",
            Self::Flawless => "Finish a race with 100% accuracy.",
            Self::Marathon => "Finish 100 races.",
            Self::Streak => "Race on 7 days in a row.",
            Self::Winner => "Win 10 multiplayer races.",
        }
    }

    pub fn earned(self, records: &[RaceRecord]) -> bool {
        match self {
            Self::Century => records.iter().any(|r| r.wpm >= 100.0 && !GameMode::from_id(&r.mode).is_some_and(|m| m.is_training())),
            Self::Flawless => records.iter().any(|r| r.accuracy >= 0.9999),
            Self::Marathon => records.len() >= 100,
            Self::Streak => longest_streak(records) >= 7,
            Self::Winner => records.iter().filter(|r| matches!(r.place, Some((1, n)) if n > 1)).count() >= 10,
        }
    }
}

/// Points for one race: words typed, weighted by speed (words × wpm / 60).
/// Training earns none.
pub fn points(r: &RaceRecord) -> u64 {
    if GameMode::from_id(&r.mode).is_some_and(|m| m.is_training()) {
        return 0;
    }
    let words = r.wpm * r.seconds / 60.0;
    (words * r.wpm / 60.0).round() as u64
}

/// Named speed tier for an average wpm.
pub fn tier(avg_wpm: f64) -> &'static str {
    match avg_wpm {
        w if w < 30.0 => "Warming up",
        w if w < 50.0 => "Steady",
        w if w < 70.0 => "Quick",
        w if w < 90.0 => "Swift",
        w if w < 110.0 => "Blazing",
        _ => "Feverish",
    }
}

fn mode_stats(mode: &str, records: &[&RaceRecord]) -> ModeStats {
    let n = records.len();
    if n == 0 {
        return ModeStats { mode: mode.into(), ..Default::default() };
    }
    let last: Vec<_> = records.iter().rev().take(10).collect();
    ModeStats {
        mode: mode.into(),
        races: n,
        avg_wpm: records.iter().map(|r| r.wpm).sum::<f64>() / n as f64,
        best_wpm: records.iter().map(|r| r.wpm).fold(0.0, f64::max),
        recent_wpm: last.iter().map(|r| r.wpm).sum::<f64>() / last.len() as f64,
        accuracy: records.iter().map(|r| r.accuracy).sum::<f64>() / n as f64,
        points: records.iter().map(|r| points(r)).sum(),
    }
}

/// Longest run of consecutive local days with at least one race.
pub fn longest_streak(records: &[RaceRecord]) -> usize {
    crate::daily::longest_streak(records, crate::daily::local_offset(crate::daily::now()))
}

impl Profile {
    pub fn from_history(name: &str, history: &History) -> Profile {
        let records = &history.records;
        let counted: Vec<&RaceRecord> = records
            .iter()
            .filter(|r| !GameMode::from_id(&r.mode).is_some_and(|m| m.is_training()))
            .collect();
        // Custom match rounds count in the overall numbers and get a row of
        // their own (they still set no personal bests or ghosts).
        let modes = GameMode::ALL
            .into_iter()
            .map(|m| m.id())
            .chain([crate::history::MATCH_MODE])
            .map(|id| {
                let rs: Vec<&RaceRecord> = records.iter().filter(|r| r.mode == id).collect();
                mode_stats(id, &rs)
            })
            .filter(|s| s.races > 0)
            .collect();
        let recent = records
            .iter()
            .enumerate()
            .rev()
            .map(|(i, r)| RaceRow {
                number: i + 1,
                mode: r.mode.clone(),
                wpm: r.wpm,
                accuracy: r.accuracy,
                seconds: r.seconds,
                points: points(r),
                place: r.place,
                timestamp: r.timestamp,
            })
            .collect();
        Profile {
            name: name.to_string(),
            since: records.iter().map(|r| r.timestamp).min(),
            seconds_typed: records.iter().map(|r| r.seconds).sum(),
            xp: history.xp(),
            overall: mode_stats("all", &counted),
            modes,
            recent,
            badges: BadgeKind::ALL.into_iter().map(|kind| Badge { kind, earned: kind.earned(records) }).collect(),
        }
    }

    /// As it's sent to other players: only the latest races.
    pub fn for_sending(mut self) -> Profile {
        self.recent.truncate(RECENT);
        self
    }

    /// Stats for one mode id, or every mode for "all".
    pub fn stats(&self, mode: &str) -> Option<&ModeStats> {
        if mode == "all" {
            Some(&self.overall)
        } else {
            self.modes.iter().find(|m| m.mode == mode)
        }
    }

    /// (level, progress to the next level)
    pub fn level(&self) -> (u32, f32) {
        level_of(self.xp)
    }

    /// Race history as CSV, oldest first.
    pub fn history_csv(history: &History) -> String {
        let mut out = String::from("race,mode,wpm,accuracy,seconds,points,timestamp\n");
        for (i, r) in history.records.iter().enumerate() {
            out += &format!(
                "{},{},{:.1},{:.4},{:.2},{},{}\n",
                i + 1,
                r.mode,
                r.wpm,
                r.accuracy,
                r.seconds,
                points(r),
                r.timestamp
            );
        }
        out
    }
}

/// A made-up rival for checking the comparison view (debug builds only).
pub fn dev_rival(p: &Profile) -> Profile {
    let mut r = p.clone();
    r.name = "rival".into();
    let tweak = |m: &mut ModeStats, k: f64| {
        m.avg_wpm *= k;
        m.best_wpm *= k;
        m.recent_wpm *= k;
        m.races = (m.races as f64 * 1.7) as usize;
        m.points = (m.points as f64 * 1.5) as u64;
    };
    tweak(&mut r.overall, 1.08);
    for (i, m) in r.modes.iter_mut().enumerate() {
        tweak(m, if i % 2 == 0 { 0.9 } else { 1.12 });
    }
    r.xp *= 2.0;
    r
}
