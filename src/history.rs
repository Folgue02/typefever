//! Local race history, stored as JSON in the platform data directory
//! (e.g. `~/.local/share/typefever/history.json` on Linux).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Mode id saved for custom match rounds. Not `custom`: that's the Custom
/// text training mode, which earns nothing and stays out of the stats.
pub const MATCH_MODE: &str = "match";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceRecord {
    /// Unix timestamp (seconds).
    pub timestamp: u64,
    pub passage: usize,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    /// Game mode id, e.g. "classic" or "sprint30". Older records are classic.
    #[serde(default = "classic")]
    pub mode: String,
    /// (place, racers) in online races; None in solo races.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<(u8, u8)>,
    /// Per expected key: [times it came up, times it was missed]. Only keys
    /// that occurred; empty in records from before it was saved.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<char, [u32; 2]>,
}

fn classic() -> String {
    "classic".into()
}

#[derive(Debug, Default)]
pub struct History {
    pub records: Vec<RaceRecord>,
    path: Option<PathBuf>,
    notice: Option<String>,
}

impl History {
    pub fn load() -> Self {
        let path = directories::ProjectDirs::from("", "", "typefever")
            .map(|d| d.data_dir().join("history.json"));
        match path {
            Some(p) => Self::load_from(p),
            None => Self::default(),
        }
    }

    /// Loads the history at `path`, never losing a damaged file.
    pub fn load_from(path: PathBuf) -> Self {
        let loaded = crate::store::load(&path);
        let notice = loaded.notice("race history");
        Self { records: loaded.value(), path: Some(path), notice }
    }

    /// Says once that the file was damaged, or that it couldn't be saved.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn push(&mut self, record: RaceRecord) {
        self.records.push(record);
        self.save_or_say();
    }

    /// Set the place of the race at `timestamp`, once an online race's
    /// results are all in.
    pub fn set_place(&mut self, timestamp: u64, place: (u8, u8)) {
        let Some(r) = self.records.iter_mut().rev().find(|r| r.timestamp == timestamp) else { return };
        if r.place != Some(place) {
            r.place = Some(place);
            self.save_or_say();
        }
    }

    fn save_or_say(&mut self) {
        if let Err(e) = self.save() {
            eprintln!("typefever: could not save history: {e}");
            self.notice = Some(format!("Couldn't save your race: {e}. It's lost if you close typefever now."));
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        crate::store::save(path, &self.records)
    }

    /// Experience: roughly the number of correct characters ever typed.
    pub fn xp(&self) -> f64 {
        xp_of(&self.records)
    }

    /// (level, progress to the next level 0..1)
    /// Average speed of the last 10 races, if any.
    pub fn recent_wpm(&self) -> Option<f32> {
        let last: Vec<f64> = self.records.iter().rev().take(10).map(|r| r.wpm).collect();
        (!last.is_empty()).then(|| (last.iter().sum::<f64>() / last.len() as f64) as f32)
    }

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
