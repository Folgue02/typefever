//! The passages, dealt like cards: none comes back before the rest have been
//! used.
//!
//! The server knows the same texts. New ones go at the end of the file: races
//! in the history remember theirs by its number.

use rand::seq::SliceRandom;

/// A new deck leaves out at most this many of the texts raced last.
const REMEMBERED: usize = 100;

pub fn load() -> Vec<String> {
    include_str!("../assets/passages.txt")
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

pub struct Deck {
    size: usize,
    left: Vec<usize>,
    last: Option<usize>,
}

impl Deck {
    /// `raced`: what was raced before, latest last. The first round leaves
    /// the latest out, so closing the game doesn't bring them back.
    pub fn new(size: usize, raced: &[usize]) -> Self {
        assert!(size > 0);
        let keep_out = &raced[raced.len().saturating_sub(REMEMBERED.min(size / 2))..];
        let mut left: Vec<usize> = (0..size).filter(|i| !keep_out.contains(i)).collect();
        left.shuffle(&mut rand::rng());
        Self { size, left, last: raced.last().copied() }
    }

    pub fn deal(&mut self) -> usize {
        if self.left.is_empty() {
            self.left = (0..self.size).collect();
            self.left.shuffle(&mut rand::rng());
            // Never the same twice in a row.
            if self.size > 1 && self.left.last() == self.last.as_ref() {
                self.left.swap(0, self.size - 1);
            }
        }
        let next = self.left.pop().unwrap_or(0);
        self.last = Some(next);
        next
    }
}
