//! Replays: the inputs of a finished race, with its text, so it can be played
//! back or raced as a ghost. The server keeps them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::history::History;
use crate::race::{Input, Keystroke, Race, Sample};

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
        // The clock starts at the first keystroke, so a timed race ends
        // `seconds` after it, not after zero.
        let start = self.inputs.first().map_or(0.0, |i| i.t());
        race.tick(start + self.seconds + 0.001);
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

/// Your replays: the races of this session, and the server's once asked for.
#[derive(Default)]
pub struct ReplayStore {
    held: BTreeMap<u64, Replay>,
    /// Race ids on the server, by timestamp.
    on_server: BTreeMap<u64, String>,
    /// Ones the server couldn't give.
    failed: BTreeSet<u64>,
}

impl ReplayStore {
    /// It can be watched, now or once the server has given it.
    pub fn has(&self, timestamp: u64) -> bool {
        self.held.contains_key(&timestamp) || self.on_server.contains_key(&timestamp)
    }

    pub fn get(&self, timestamp: u64) -> Option<&Replay> {
        self.held.get(&timestamp)
    }

    /// What to ask the server for, if it isn't here yet.
    pub fn server_id(&self, timestamp: u64) -> Option<&str> {
        self.on_server.get(&timestamp).map(String::as_str)
    }

    pub fn failed(&self, timestamp: u64) -> bool {
        self.failed.contains(&timestamp)
    }

    pub fn add(&mut self, replay: Replay) {
        self.held.insert(replay.timestamp, replay);
    }

    pub fn on_server(&mut self, timestamp: u64, race_id: String) {
        self.on_server.insert(timestamp, race_id);
    }

    /// The server's answer for one of yours: its timestamp. None if
    /// the race isn't yours.
    pub fn arrived(&mut self, race_id: &str, replay: Option<Replay>) -> Option<u64> {
        let timestamp = *self.on_server.iter().find(|(_, id)| *id == race_id)?.0;
        match replay {
            Some(r) => {
                self.failed.remove(&timestamp);
                self.add(Replay { timestamp, ..r });
            }
            None => {
                self.failed.insert(timestamp);
            }
        }
        Some(timestamp)
    }

    /// The fastest race that has a replay, as a ghost to race against.
    pub fn best(&self, history: &History) -> Option<u64> {
        history
            .records
            .iter()
            .filter(|r| self.has(r.timestamp) && r.mode != "custom" && r.mode != crate::history::MATCH_MODE)
            .max_by(|a, b| a.wpm.total_cmp(&b.wpm))
            .map(|r| r.timestamp)
    }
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
