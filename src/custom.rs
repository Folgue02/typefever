//! Custom matches: the squad split into two teams plays a set of rounds.
//! Everyone types the same text each round; the team with the higher
//! average speed takes it. Best of N, total average breaks a tie.

use serde::{Deserialize, Serialize};

/// Most rounds a match can have.
pub const MAX_ROUNDS: u8 = 15;
/// Default grace time: a round ends this long after its first finisher.
pub const GRACE: u16 = 50;
/// Grace time limits and step, seconds.
pub const GRACE_MIN: u16 = 10;
pub const GRACE_MAX: u16 = 120;
pub const GRACE_STEP: u16 = 5;
/// ...or this long after "go" if nobody finishes.
pub const MAX_ROUND: f64 = 300.0;
/// Scoreboard time between rounds.
pub const BREAK: f64 = 8.0;
/// Team names, by index.
pub const TEAMS: [&str; 2] = ["Team A", "Team B"];

/// The match the leader is setting up. Shared as lobby data.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Setup {
    pub mode: String,
    pub rounds: u8,
    /// Players the leader placed; anyone else is balanced in.
    pub teams: Vec<(u64, u8)>,
    /// Play every round even once a team can't be caught (else best of).
    #[serde(default)]
    pub play_all: bool,
    /// Seconds a round goes on after its first finisher.
    #[serde(default = "default_grace")]
    pub grace: u16,
}

fn default_grace() -> u16 {
    GRACE
}

impl Default for Setup {
    fn default() -> Self {
        Self { mode: "classic".into(), rounds: 3, teams: Vec::new(), play_all: false, grace: GRACE }
    }
}

impl Setup {
    /// Every member's team, in member order: placed players keep their team,
    /// the rest join whichever team is smaller.
    pub fn teams_for(&self, members: &[u64]) -> Vec<(u64, u8)> {
        let mut out: Vec<(u64, u8)> = members
            .iter()
            .filter_map(|id| self.teams.iter().find(|(p, _)| p == id).map(|&(_, t)| (*id, t.min(1))))
            .collect();
        for id in members {
            if !out.iter().any(|(p, _)| p == id) {
                let a = out.iter().filter(|(_, t)| *t == 0).count();
                let b = out.len() - a;
                out.push((*id, if a <= b { 0 } else { 1 }));
            }
        }
        members.iter().filter_map(|id| out.iter().find(|(p, _)| p == id).copied()).collect()
    }

    /// Put `id` on `team`, fixing everyone's current team so nobody else moves.
    pub fn place(&mut self, members: &[u64], id: u64, team: u8) {
        self.teams = self.teams_for(members);
        if let Some(e) = self.teams.iter_mut().find(|(p, _)| *p == id) {
            e.1 = team.min(1);
        }
    }

    /// Random, even teams.
    pub fn shuffle(&mut self, members: &[u64], seed: u64) {
        let mut ids = members.to_vec();
        // Small xorshift so the order doesn't depend on the member list.
        let mut x = seed | 1;
        for i in (1..ids.len()).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ids.swap(i, (x % (i as u64 + 1)) as usize);
        }
        self.teams = ids.iter().enumerate().map(|(i, &id)| (id, (i % 2) as u8)).collect();
    }
}

/// Sent with each round's start.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Round {
    /// The match this round belongs to.
    pub id: u32,
    /// 1-based.
    pub round: u8,
    pub rounds: u8,
    pub teams: Vec<(u64, u8)>,
    #[serde(default)]
    pub play_all: bool,
    #[serde(default = "default_grace")]
    pub grace: u16,
}

/// How a round went, worked out by the leader and sent to everyone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RoundResult {
    pub round: u8,
    /// Each player's speed this round (players who left are missing).
    pub wpm: Vec<(u64, f32)>,
    pub avg: [f32; 2],
    pub winner: Option<u8>,
}

impl RoundResult {
    pub fn new(round: u8, teams: &[(u64, u8)], wpm: Vec<(u64, f32)>) -> Self {
        let mut sum = [0.0f32; 2];
        let mut n = [0u32; 2];
        for (id, w) in &wpm {
            if let Some(&(_, t)) = teams.iter().find(|(p, _)| p == id) {
                sum[t as usize] += w;
                n[t as usize] += 1;
            }
        }
        let avg = [0, 1].map(|t| if n[t] > 0 { sum[t] / n[t] as f32 } else { 0.0 });
        let winner = if (avg[0] - avg[1]).abs() < 0.05 {
            None
        } else if avg[0] > avg[1] {
            Some(0)
        } else {
            Some(1)
        };
        Self { round, wpm, avg, winner }
    }
}

/// A match in progress (or just over), as every player sees it.
#[derive(Clone, Debug)]
pub struct Match {
    pub id: u32,
    pub mode: String,
    pub rounds: u8,
    pub teams: Vec<(u64, u8)>,
    pub results: Vec<RoundResult>,
    /// Stopped before all its rounds were played (by the leader, or a team emptied).
    pub ended: bool,
    /// Every round is played, even once it's decided.
    pub play_all: bool,
    /// Seconds a round goes on after its first finisher.
    pub grace: u16,
}

impl Match {
    pub fn from_round(r: &Round, mode: &str) -> Self {
        Self { id: r.id, mode: mode.to_string(), rounds: r.rounds, teams: r.teams.clone(), results: Vec::new(), ended: false, play_all: r.play_all, grace: r.grace }
    }

    /// A new match from the leader's setup.
    pub fn from_setup(id: u32, setup: &Setup, teams: Vec<(u64, u8)>) -> Self {
        Self { id, mode: setup.mode.clone(), rounds: setup.rounds.clamp(1, MAX_ROUNDS), teams, results: Vec::new(), ended: false, play_all: setup.play_all, grace: setup.grace }
    }

    /// The start message for round `round`.
    pub fn round(&self, round: u8) -> Round {
        Round { id: self.id, round, rounds: self.rounds, teams: self.teams.clone(), play_all: self.play_all, grace: self.grace }
    }

    pub fn team_of(&self, id: u64) -> Option<u8> {
        self.teams.iter().find(|(p, _)| *p == id).map(|&(_, t)| t)
    }

    /// Rounds won by each team.
    pub fn score(&self) -> [u8; 2] {
        let mut s = [0, 0];
        for r in &self.results {
            if let Some(t) = r.winner {
                s[t as usize] += 1;
            }
        }
        s
    }

    /// Team averages added up over the rounds played.
    pub fn totals(&self) -> [f32; 2] {
        self.results.iter().fold([0.0, 0.0], |acc, r| [acc[0] + r.avg[0], acc[1] + r.avg[1]])
    }

    /// Over once a team can't be caught, or every round is played.
    pub fn is_over(&self) -> bool {
        if self.ended {
            return true;
        }
        let s = self.score();
        let left = self.rounds as usize - self.results.len().min(self.rounds as usize);
        if self.play_all {
            return left == 0;
        }
        self.results.len() >= self.rounds as usize || s[0] as usize > s[1] as usize + left || s[1] as usize > s[0] as usize + left
    }

    /// The winning team once it's over: more rounds, then the higher total.
    pub fn winner(&self) -> Option<u8> {
        if !self.is_over() {
            return None;
        }
        let (s, t) = (self.score(), self.totals());
        match s[0].cmp(&s[1]) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal if (t[0] - t[1]).abs() < 0.05 => None,
            std::cmp::Ordering::Equal => Some(if t[0] > t[1] { 0 } else { 1 }),
        }
    }

    /// The next round number, if the match isn't over.
    pub fn next_round(&self) -> Option<u8> {
        (!self.is_over()).then_some(self.results.len() as u8 + 1)
    }
}

/// When a round ends for everyone: `grace` seconds after the first finish
/// (seconds from "go"), and never later than `MAX_ROUND`.
pub fn round_end(go_at: f64, first_finish: Option<f64>, grace: u16) -> f64 {
    let cap = go_at + MAX_ROUND;
    first_finish.map_or(cap, |s| (go_at + s + grace as f64).min(cap))
}

/// "Best of 5", "Play all 4 rounds", "1 round".
pub fn length_label(rounds: u8, play_all: bool) -> String {
    match (rounds, play_all) {
        (1, _) => "1 round".into(),
        (n, true) => format!("All {n} rounds"),
        (n, false) => format!("Best of {n}"),
    }
}

#[cfg(test)]
mod tests;
