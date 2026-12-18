//! Replays: the inputs of a finished race, with its text, so it can be played
//! back or raced as a ghost. One small JSON file per race in
//! `<data dir>/replays/<timestamp>.json`, named after the race's history record.
//!
//! Only some are kept: the latest `KEEP_LATEST` races and the best race of
//! each mode. Older replays are deleted; their stats stay in the history.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::history::History;
use crate::race::{Input, Keystroke, Race, Sample};

pub const KEEP_LATEST: usize = 100;
/// Bumped if the format or the race rules change in a way old replays can't follow.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replay {
    pub version: u32,
    /// Same as the race's history record.
    pub timestamp: u64,
    pub mode: String,
    /// Who typed it.
    pub name: String,
    pub text: String,
    pub time_limit: Option<f64>,
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub inputs: Vec<Input>,
}

impl Replay {
    /// A fresh race with this replay's text and rules.
    pub fn new_race(&self) -> Race {
        match self.time_limit {
            Some(l) => Race::timed(&self.text, l),
            None => Race::new(&self.text),
        }
    }

    /// Plays the whole replay once: its wpm curve and when each mistake happened.
    pub fn analyse(&self) -> (Vec<Sample>, Vec<f64>) {
        let mut race = self.new_race();
        let mut mistakes = Vec::new();
        for &input in &self.inputs {
            let t = input.t();
            // Sample on whole seconds, the same as during a live race.
            race.tick(t);
            if race.apply(input) == Keystroke::Wrong {
                mistakes.push(t);
            }
        }
        race.tick(self.seconds);
        let samples = race.result().map(|r| r.samples).unwrap_or_default();
        (samples, mistakes)
    }
}

/// The race state of a replay at a moment, moved forward cheaply as time passes.
pub struct Playhead {
    pub race: Race,
    next: usize,
    t: f64,
}

impl Playhead {
    pub fn new(replay: &Replay) -> Self {
        Self { race: replay.new_race(), next: 0, t: 0.0 }
    }

    /// Moves to `t` seconds since the replay's start. Going back rebuilds it.
    pub fn seek(&mut self, replay: &Replay, t: f64) {
        if t < self.t {
            *self = Self::new(replay);
        }
        while let Some(&input) = replay.inputs.get(self.next) {
            if input.t() > t {
                break;
            }
            self.race.apply(input);
            self.next += 1;
        }
        self.race.tick(t.min(replay.seconds));
        self.t = t;
    }

    /// Time the playhead is at, clamped to the race (for wpm and the clock).
    pub fn now(&self, replay: &Replay) -> f64 {
        self.t.min(replay.seconds)
    }
}

/// Replays on disk.
#[derive(Default)]
pub struct ReplayStore {
    dir: Option<PathBuf>,
    /// Timestamps that have a replay file.
    index: BTreeSet<u64>,
}

impl ReplayStore {
    pub fn load() -> Self {
        let dir = directories::ProjectDirs::from("", "", "typefever").map(|d| d.data_dir().join("replays"));
        let index = dir
            .as_ref()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json")?.parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        Self { dir, index }
    }

    pub fn has(&self, timestamp: u64) -> bool {
        self.index.contains(&timestamp)
    }

    pub fn timestamps(&self) -> &BTreeSet<u64> {
        &self.index
    }

    fn path(&self, timestamp: u64) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("{timestamp}.json")))
    }

    pub fn get(&self, timestamp: u64) -> Option<Replay> {
        if !self.has(timestamp) {
            return None;
        }
        let text = std::fs::read_to_string(self.path(timestamp)?).ok()?;
        let r: Replay = serde_json::from_str(&text).ok()?;
        (r.version == VERSION).then_some(r)
    }

    /// Saves a replay, then drops the ones no longer worth keeping.
    pub fn save(&mut self, replay: &Replay, history: &History) {
        let Some(path) = self.path(replay.timestamp) else { return };
        let result = (|| {
            std::fs::create_dir_all(path.parent().expect("replay dir"))?;
            std::fs::write(&path, serde_json::to_string(replay)?)
        })();
        match result {
            Ok(()) => {
                self.index.insert(replay.timestamp);
                self.prune(history);
            }
            Err(e) => eprintln!("typefever: could not save replay: {e}"),
        }
    }

    /// Keeps the latest races and each mode's best; deletes the rest.
    fn prune(&mut self, history: &History) {
        let keep = keep_set(history, &self.index);
        let drop: Vec<u64> = self.index.iter().filter(|t| !keep.contains(t)).copied().collect();
        for t in drop {
            if let Some(p) = self.path(t) {
                let _ = std::fs::remove_file(p);
            }
            self.index.remove(&t);
        }
    }

    /// The fastest race that still has a replay, as a ghost to race against.
    pub fn best(&self, history: &History) -> Option<u64> {
        history
            .records
            .iter()
            .filter(|r| self.has(r.timestamp) && r.mode != "custom")
            .max_by(|a, b| a.wpm.total_cmp(&b.wpm))
            .map(|r| r.timestamp)
    }
}

/// Timestamps to keep: the latest `KEEP_LATEST` races, and each mode's
/// fastest race among those that have a replay.
fn keep_set(history: &History, have: &BTreeSet<u64>) -> BTreeSet<u64> {
    let mut keep: BTreeSet<u64> = history.records.iter().rev().take(KEEP_LATEST).map(|r| r.timestamp).collect();
    let mut modes: Vec<&str> = history.records.iter().map(|r| r.mode.as_str()).collect();
    modes.sort_unstable();
    modes.dedup();
    for m in modes {
        if let Some(best) = history
            .of_mode(m)
            .filter(|r| have.contains(&r.timestamp))
            .max_by(|a, b| a.wpm.total_cmp(&b.wpm))
        {
            keep.insert(best.timestamp);
        }
    }
    keep
}

/// A made-up run of `text` at about `wpm`, with one fixed mistake (debug screens).
pub fn demo(text: &str, name: &str, wpm: f64) -> Replay {
    let per_char = 60.0 / (wpm * 5.0);
    let mut race = Race::new(text);
    let mut t = 0.0;
    for (i, c) in text.chars().enumerate() {
        if i == 40 {
            race.type_char('#', t);
            t += per_char * 2.0;
            race.backspace(t);
            t += per_char;
        }
        // A little unevenness, so the wpm curve isn't flat.
        let wobble = 1.0 + 0.35 * ((i as f64) * 0.7).sin();
        race.type_char(c, t);
        t += per_char * wobble;
    }
    let r = race.result().expect("demo finishes");
    Replay {
        version: VERSION,
        timestamp: 0,
        mode: "classic".into(),
        name: name.into(),
        text: text.into(),
        time_limit: None,
        wpm: r.wpm,
        accuracy: r.accuracy,
        seconds: r.seconds,
        inputs: r.inputs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::RaceRecord;

    fn rec(ts: u64, wpm: f64, mode: &str) -> RaceRecord {
        RaceRecord { timestamp: ts, passage: 0, wpm, accuracy: 1.0, seconds: 10.0, mode: mode.into(), place: None }
    }

    #[test]
    fn keeps_latest_and_each_modes_best() {
        let mut h = History::default();
        h.records.push(rec(1, 150.0, "classic"));
        h.records.push(rec(2, 40.0, "sprint30"));
        for i in 0..KEEP_LATEST as u64 {
            h.records.push(rec(100 + i, 60.0, "classic"));
        }
        let have: BTreeSet<u64> = h.records.iter().map(|r| r.timestamp).collect();
        let keep = keep_set(&h, &have);
        assert!(keep.contains(&1), "best classic kept");
        assert!(keep.contains(&2), "best sprint kept");
        assert_eq!(keep.len(), KEEP_LATEST + 2);
    }

    #[test]
    fn playhead_matches_a_full_run_and_can_go_back() {
        let mut race = Race::new("hi there");
        let mut t = 5.0;
        for c in "hi there".chars() {
            race.type_char(c, t);
            t += 0.2;
        }
        let r = race.result().unwrap();
        let replay = Replay {
            version: VERSION,
            timestamp: 1,
            mode: "classic".into(),
            name: "me".into(),
            text: "hi there".into(),
            time_limit: None,
            wpm: r.wpm,
            accuracy: r.accuracy,
            seconds: r.seconds,
            inputs: r.inputs,
        };
        let mut p = Playhead::new(&replay);
        p.seek(&replay, 0.5);
        assert_eq!(p.race.typed_len(), 3);
        p.seek(&replay, 10.0);
        assert!(p.race.is_finished());
        p.seek(&replay, 0.1);
        assert_eq!(p.race.typed_len(), 1);
    }
}
