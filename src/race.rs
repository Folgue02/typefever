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
    missed: BTreeMap<char, u32>,
    samples: Vec<Sample>,
    /// Timed modes end when this many seconds have passed.
    time_limit: Option<f64>,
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
        if let (Some(limit), Some(start), None) = (self.time_limit, self.started_at, self.finished_at) {
            if now - start >= limit {
                let end = start + limit;
                self.finished_at = Some(end);
                self.push_sample(end);
            }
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
            self.push_sample(now);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn type_str(race: &mut Race, s: &str, start: f64, step: f64) -> f64 {
        let mut t = start;
        for c in s.chars() {
            race.type_char(c, t);
            t += step;
        }
        t
    }

    #[test]
    fn perfect_race_finishes_with_full_accuracy() {
        let mut race = Race::new("hello world");
        // 11 chars over 6 seconds → (11/5) / (6/60) = 22 wpm
        type_str(&mut race, "hello world", 0.0, 0.6);
        assert!(race.is_finished());
        let r = race.result().unwrap();
        assert_eq!(r.accuracy, 1.0);
        assert!((r.seconds - 6.0).abs() < 1e-9);
        assert!((r.wpm - 22.0).abs() < 1e-9);
    }

    #[test]
    fn errors_must_be_fixed_before_finishing() {
        let mut race = Race::new("abc");
        assert_eq!(race.type_char('a', 0.0), Keystroke::Correct);
        assert_eq!(race.type_char('x', 1.0), Keystroke::Wrong);
        // Even the right letter counts as wrong while an error is pending.
        assert_eq!(race.type_char('c', 2.0), Keystroke::Wrong);
        assert!(!race.is_finished());
        assert_eq!(race.correct_len(), 1);
        race.backspace(2.5);
        race.backspace(2.5);
        type_str(&mut race, "bc", 3.0, 1.0);
        assert!(race.is_finished());
        assert_eq!(race.missed.get(&'b'), Some(&1));
        assert_eq!(race.missed.len(), 1);
        // 5 keystrokes, 2 wrong
        assert!((race.accuracy() - 0.6).abs() < 1e-9);
    }

    #[test]
    fn wrong_tail_is_capped() {
        let mut race = Race::new("a".repeat(50).as_str());
        for _ in 0..MAX_WRONG_TAIL {
            assert_eq!(race.type_char('z', 0.0), Keystroke::Wrong);
        }
        assert_eq!(race.type_char('z', 0.0), Keystroke::Ignored);
    }

    #[test]
    fn timed_race_ends_on_the_clock() {
        let mut race = Race::timed("abcdefghijklmnopqrstuvwxyz", 10.0);
        type_str(&mut race, "abcde", 0.0, 1.0);
        assert!(!race.is_finished());
        assert_eq!(race.remaining(6.0), Some(4.0));
        race.tick(10.5);
        assert!(race.is_finished());
        // Keys after the end don't count.
        assert_eq!(race.type_char('f', 11.0), Keystroke::Ignored);
        let r = race.result().unwrap();
        assert!((r.seconds - 10.0).abs() < 1e-9);
        // 5 chars in 10 s → (5/5) / (10/60) = 6 wpm
        assert!((r.wpm - 6.0).abs() < 1e-9);
    }

    #[test]
    fn delete_word_removes_current_word() {
        let mut race = Race::new("one two three");
        type_str(&mut race, "one tw", 0.0, 0.1);
        race.delete_word(1.0);
        assert_eq!(race.typed_len(), 4);
        race.delete_word(1.0);
        assert_eq!(race.typed_len(), 0);
    }

    #[test]
    fn replaying_inputs_rebuilds_the_race() {
        let mut race = Race::new("ab cd");
        race.type_char('a', 10.0);
        race.type_char('x', 10.3);
        race.backspace(10.5);
        type_str(&mut race, "b cd", 10.8, 0.25);
        let r = race.result().unwrap();
        let mut copy = Race::new("ab cd");
        for i in &r.inputs {
            copy.apply(*i);
        }
        let c = copy.result().unwrap();
        assert_eq!(c.errors, r.errors);
        assert!((c.seconds - r.seconds).abs() < 0.002);
        assert_eq!(r.inputs[2], Input(500, BACKSPACE));
    }

    #[test]
    fn samples_once_per_second() {
        let mut race = Race::new("abcdefghij");
        race.type_char('a', 0.0);
        for i in 1..=30 {
            race.tick(f64::from(i) * 0.1);
        }
        assert_eq!(race.samples.len(), 3);
    }
}
