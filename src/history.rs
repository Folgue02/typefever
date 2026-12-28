//! Your races. The server keeps them; the game holds them in memory while it
//! runs, and nothing is written to this computer.

use std::collections::{BTreeMap, HashSet};

/// Mode id for custom match rounds. Not `custom`: that's the Custom
/// text training mode, which earns nothing and stays out of the stats.
pub const MATCH_MODE: &str = "match";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RaceRecord {
    /// The race's `clientRaceId` on the server.
    pub id: String,
    /// The server has it.
    pub sent: bool,
    /// Unix timestamp (seconds).
    pub timestamp: u64,
    /// Number of the text, or of a sprint's first one. None for words.
    pub passage: Option<usize>,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    /// Game mode id, e.g. "classic" or "sprint30", or `MATCH_MODE`.
    pub mode: String,
    /// (place, racers) in online races; None in solo races.
    pub place: Option<(u8, u8)>,
    /// Per expected key: [times it came up, times it was missed]. Only keys
    /// that occurred.
    pub keys: BTreeMap<char, [u32; 2]>,
}

#[derive(Debug, Default)]
pub struct History {
    /// Oldest first; no two have the same timestamp.
    pub records: Vec<RaceRecord>,
}

impl History {
    pub fn push(&mut self, record: RaceRecord) {
        self.records.push(record);
    }

    pub fn find(&mut self, id: &str) -> Option<&mut RaceRecord> {
        self.records.iter_mut().rev().find(|r| r.id == id)
    }

    /// Takes in what the server has. Races from this session that it doesn't
    /// have stay, until the game closes.
    pub fn merge(&mut self, server: Vec<RaceRecord>) {
        let theirs: HashSet<String> = server.iter().map(|r| r.id.clone()).collect();
        for r in &mut self.records {
            r.sent |= theirs.contains(&r.id);
        }
        // One you raced just now keeps its time here: replays go by it.
        let ours: HashSet<String> = self.records.iter().map(|r| r.id.clone()).collect();
        self.records.extend(server.into_iter().filter(|r| !ours.contains(&r.id)));
        self.records.sort_by_key(|r| r.timestamp);
        for i in 1..self.records.len() {
            self.records[i].timestamp = self.records[i].timestamp.max(self.records[i - 1].timestamp + 1);
        }
    }

    /// Experience: roughly the number of correct characters ever typed.
    pub fn xp(&self) -> f64 {
        xp_of(&self.records)
    }

    /// Average speed of the last 10 races, if any.
    pub fn recent_wpm(&self) -> Option<f32> {
        let last: Vec<f64> = self.records.iter().rev().take(10).map(|r| r.wpm).collect();
        (!last.is_empty()).then(|| (last.iter().sum::<f64>() / last.len() as f64) as f32)
    }

    /// (level, progress to the next level 0..1)
    pub fn level(&self) -> (u32, f32) {
        level_of(self.xp())
    }

    /// Records of one game mode, oldest first.
    pub fn of_mode<'a>(&'a self, mode: &'a str) -> impl Iterator<Item = &'a RaceRecord> + 'a {
        self.records.iter().filter(move |r| r.mode == mode)
    }
}

/// Experience from these races.
pub fn xp_of(records: &[RaceRecord]) -> f64 {
    records.iter().map(|r| r.wpm * r.seconds / 12.0).sum()
}

/// (level, progress to the next level 0..1) for an amount of experience.
pub fn level_of(xp: f64) -> (u32, f32) {
    let x = (xp.max(0.0) / 150.0).sqrt();
    (x.floor() as u32 + 1, x.fract() as f32)
}

/// Experience needed to go from `level` to the next one.
pub fn xp_for_level(level: u32) -> f64 {
    let l = level as f64;
    150.0 * (l * l - (l - 1.0) * (l - 1.0))
}
