//! Core race logic, independent of any UI. Time is passed in as seconds
//! (`now`) so the logic is deterministic and easy to test.

use std::collections::BTreeMap;

/// How many wrong characters may pile up past the first mistake before
/// further input is ignored (TypeRacer-style: fix your error first).
pub const MAX_WRONG_TAIL: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keystroke {
    Correct,
    Wrong,
    Ignored,
}

/// One recorded input: milliseconds since the race started, and the key.
/// `BACKSPACE` and `DELETE_WORD` stand for those keys. Stored as a 2-tuple
/// so replays stay small (`[1234,"a"]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Input(pub u32, pub char);

pub const BACKSPACE: char = '\u{8}';
pub const DELETE_WORD: char = '\u{17}';

impl Input {
    pub fn t(self) -> f64 {
        f64::from(self.0) / 1000.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Seconds since the race started.
    pub t: f64,
    pub wpm: f64,
}

#[derive(Debug, Clone)]
pub struct Race {
    text: Vec<char>,
    typed: Vec<char>,
    started_at: Option<f64>,
    finished_at: Option<f64>,
    keystrokes: u32,
    errors: u32,
    /// Expected character -> times it was mistyped.
    pub missed: BTreeMap<char, u32>,
    pub samples: Vec<Sample>,
    /// Timed modes end when this many seconds have passed.
    time_limit: Option<f64>,
    /// Ended by `cut`, not by finishing.
    was_cut: bool,
    /// Every input that changed the race, for replays and ghosts.
    inputs: Vec<Input>,
}

#[derive(Debug, Clone)]
pub struct RaceResult {
    pub wpm: f64,
    pub accuracy: f64,
    pub seconds: f64,
    pub errors: u32,
    pub samples: Vec<Sample>,
    pub missed: BTreeMap<char, u32>,
    pub inputs: Vec<Input>,
}

impl RaceResult {
    /// Speed counting mistakes too: correct speed over accuracy.
    pub fn raw_wpm(&self) -> f64 {
        if self.accuracy > 0.0 { self.wpm / self.accuracy } else { self.wpm }
    }

    /// How steady the speed was over the race, 0..100: 100 minus the
    /// spread of the speed samples as a share of their mean.
    pub fn consistency(&self) -> f64 {
        consistency(&self.samples)
    }
}

/// How steady a speed curve was, 0..100: 100 minus the spread of the
/// samples as a share of their mean.
pub fn consistency(samples: &[Sample]) -> f64 {
    // The first couple of seconds swing wildly; leave them out.
    let v: Vec<f64> = samples.iter().filter(|s| s.t >= 2.0).map(|s| s.wpm).collect();
    if v.len() < 2 {
        return 100.0;
    }
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    if mean <= 0.0 {
        return 0.0;
    }
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64;
    (100.0 * (1.0 - var.sqrt() / mean)).clamp(0.0, 100.0)
}

impl Race {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.chars().collect(),
            typed: Vec::new(),
            started_at: None,
            finished_at: None,
            keystrokes: 0,
            errors: 0,
            missed: BTreeMap::new(),
            samples: Vec::new(),
            time_limit: None,
            was_cut: false,
            inputs: Vec::new(),
        }
    }

    /// A race that ends after `seconds`, scored on what was typed correctly.
    pub fn timed(text: &str, seconds: f64) -> Self {
        Self {
            time_limit: Some(seconds),
            ..Self::new(text)
        }
    }

    pub fn time_limit(&self) -> Option<f64> {
        self.time_limit
    }

    /// Seconds left in a timed race.
    pub fn remaining(&self, now: f64) -> Option<f64> {
        self.time_limit.map(|l| (l - self.elapsed(now)).max(0.0))
    }

    /// Ends a timed race whose clock has run out.
    fn check_time(&mut self, now: f64) {
        if let (Some(limit), Some(start), None) = (self.time_limit, self.started_at, self.finished_at)
            && now - start >= limit {
                let end = start + limit;
                self.finished_at = Some(end);
                self.push_sample(end);
            }
    }

    pub fn text(&self) -> &[char] {
        &self.text
    }

    pub fn typed_len(&self) -> usize {
        self.typed.len()
    }

    /// Length of the prefix typed correctly.
    pub fn correct_len(&self) -> usize {
        self.typed
            .iter()
            .zip(&self.text)
            .take_while(|(a, b)| a == b)
            .count()
    }

    /// Too many wrong letters: nothing more goes in until some are deleted.
    pub fn is_blocked(&self) -> bool {
        !self.is_finished() && self.typed.len() - self.correct_len() >= MAX_WRONG_TAIL
    }

    pub fn has_started(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn is_finished(&self) -> bool {
        self.finished_at.is_some()
    }

    /// 0..1: share of the text typed, or of the time used in timed races.
    pub fn progress_at(&self, now: f64) -> f32 {
        match self.time_limit {
            Some(limit) => (self.elapsed(now) / limit).clamp(0.0, 1.0) as f32,
            None => self.progress(),
        }
    }

    pub fn progress(&self) -> f32 {
        if self.text.is_empty() {
            return 1.0;
        }
        self.correct_len() as f32 / self.text.len() as f32
    }

    /// Starts the clock before any key, so racers online all start together.
    pub fn start_at(&mut self, at: f64) {
        if self.started_at.is_none() {
            self.started_at = Some(at);
        }
    }

    pub fn type_char(&mut self, c: char, now: f64) -> Keystroke {
        self.check_time(now);
        if self.is_finished() || self.typed.len() >= self.text.len() {
            return Keystroke::Ignored;
        }
        let correct_len = self.correct_len();
        if self.typed.len() - correct_len >= MAX_WRONG_TAIL {
            return Keystroke::Ignored;
        }
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }

        self.log(c, now);
        self.keystrokes += 1;
        let expected = self.text[self.typed.len()];
        let in_error = self.typed.len() > correct_len;
        let ok = !in_error && c == expected;
        if !ok {
            self.errors += 1;
            if !in_error {
                *self.missed.entry(expected).or_insert(0) += 1;
            }
        }
        self.typed.push(c);

        if self.correct_len() == self.text.len() {
            self.finished_at = Some(now);
            self.push_sample(now);
        }
        if ok { Keystroke::Correct } else { Keystroke::Wrong }
    }

    pub fn backspace(&mut self, now: f64) {
        if !self.is_finished() && !self.typed.is_empty() {
            self.log(BACKSPACE, now);
            self.typed.pop();
        }
    }

    /// Ctrl+Backspace: delete back to the start of the current word.
    pub fn delete_word(&mut self, now: f64) {
        if self.is_finished() || self.typed.is_empty() {
            return;
        }
        self.log(DELETE_WORD, now);
        while self.typed.last() == Some(&' ') {
            self.typed.pop();
        }
        while matches!(self.typed.last(), Some(c) if *c != ' ') {
            self.typed.pop();
        }
    }

    fn log(&mut self, c: char, now: f64) {
        if let Some(start) = self.started_at {
            let ms = ((now - start).max(0.0) * 1000.0).round() as u32;
            self.inputs.push(Input(ms, c));
        }
    }

    /// Applies a recorded input at its own time (`now` = seconds since start).
    pub fn apply(&mut self, input: Input) -> Keystroke {
        let t = input.t();
        match input.1 {
            BACKSPACE => {
                self.backspace(t);
                Keystroke::Ignored
            }
            DELETE_WORD => {
                self.delete_word(t);
                Keystroke::Ignored
            }
            c => self.type_char(c, t),
        }
    }

    pub fn elapsed(&self, now: f64) -> f64 {
        match (self.started_at, self.finished_at) {
            (Some(s), Some(f)) => f - s,
            (Some(s), None) => now - s,
            _ => 0.0,
        }
    }

    /// Words per minute, using the standard "5 characters = 1 word".
    pub fn wpm(&self, now: f64) -> f64 {
        let secs = self.elapsed(now);
        if secs < 0.5 {
            return 0.0;
        }
        (self.correct_len() as f64 / 5.0) / (secs / 60.0)
    }

    pub fn accuracy(&self) -> f64 {
        if self.keystrokes == 0 {
            return 1.0;
        }
        f64::from(self.keystrokes - self.errors) / f64::from(self.keystrokes)
    }

    /// Call once per frame; records one WPM sample per elapsed second.
    pub fn tick(&mut self, now: f64) {
        self.check_time(now);
        if !self.has_started() || self.is_finished() {
            return;
        }
        let next = self.samples.last().map_or(1.0, |s| s.t.floor() + 1.0);
        if self.elapsed(now) >= next {
            self.push_sample(now);
        }
    }

    fn push_sample(&mut self, now: f64) {
        self.samples.push(Sample {
            t: self.elapsed(now),
            wpm: self.wpm(now),
        });
    }

    /// Ends the race now (a custom match round's cutoff).
    pub fn cut(&mut self, now: f64) {
        if self.has_started() && !self.is_finished() {
            self.finished_at = Some(now);
            self.was_cut = true;
            self.push_sample(now);
        }
    }

    pub fn was_cut(&self) -> bool {
        self.was_cut
    }

    /// Per expected key: [times it came up, times it was missed], for the
    /// part of the text the race reached (a miss counts the key's position
    /// as reached). Misses are capped at occurrences, so a key retried at the
    /// same spot can't go past 100%.
    pub fn key_counts(&self) -> BTreeMap<char, [u32; 2]> {
        let correct = self.correct_len();
        let reached = (correct + usize::from(self.typed.len() > correct)).min(self.text.len());
        let mut keys: BTreeMap<char, [u32; 2]> = BTreeMap::new();
        for &c in &self.text[..reached] {
            keys.entry(c).or_default()[0] += 1;
        }
        for (c, &n) in &self.missed {
            if let Some(k) = keys.get_mut(c) {
                k[1] = n.min(k[0]);
            }
        }
        keys
    }

    pub fn result(&self) -> Option<RaceResult> {
        let end = self.finished_at?;
        Some(RaceResult {
            wpm: self.wpm(end),
            accuracy: self.accuracy(),
            seconds: self.elapsed(end),
            errors: self.errors,
            samples: self.samples.clone(),
            missed: self.missed.clone(),
            inputs: self.inputs.clone(),
        })
    }
}
