//! Casual lobbies: nobody owns them. Players vote on the next mode, then
//! race it for a few rounds, then vote again. One player's game quietly runs
//! the clock (Steam's lobby owner); if they leave, another takes over.

use serde::{Deserialize, Serialize};

/// Rounds of each voted mode.
pub const ROUNDS: u8 = 3;
/// Seconds the others get once someone has finished a round.
pub const CUTOFF: f64 = 30.0;
/// A round ends by this many seconds after the start, finished or not.
pub const MAX_ROUND: f64 = 300.0;
/// How long a vote stays open.
pub const VOTE: f64 = 20.0;
/// Results break between rounds, and before the next vote.
pub const BREAK: f64 = 10.0;
/// Modes a vote picks from.
pub const POOL: [&str; 4] = ["classic", "words", "sprint30", "sprint60"];
/// Modes on each ballot.
pub const CHOICES: usize = 3;
/// The lobby "mode" value quick match looks for.
pub const LOBBY_MODE: &str = "casual";

/// The modes up for a vote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ballot {
    pub id: u32,
    pub options: Vec<String>,
}

impl Ballot {
    /// `CHOICES` modes from the pool, picked by `seed`, in pool order.
    pub fn new(id: u32, seed: u64) -> Self {
        let mut pool: Vec<usize> = (0..POOL.len()).collect();
        let mut s = seed;
        while pool.len() > CHOICES {
            s = mix(s);
            pool.remove((s % pool.len() as u64) as usize);
        }
        Self { id, options: pool.into_iter().map(|i| POOL[i].to_string()).collect() }
    }

    /// Votes per option. `votes`: each voter's (ballot id, mode); votes for
    /// another ballot or a mode not on this one don't count.
    pub fn counts(&self, votes: &[(u32, String)]) -> Vec<usize> {
        self.options
            .iter()
            .map(|o| votes.iter().filter(|(id, m)| *id == self.id && m == o).count())
            .collect()
    }

    /// The most voted mode; ties (and no votes) are settled by `seed`.
    pub fn winner(&self, votes: &[(u32, String)], seed: u64) -> String {
        let counts = self.counts(votes);
        let top = counts.iter().copied().max().unwrap_or(0);
        let tied: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] == top).collect();
        let pick = tied[(mix(seed) % tied.len() as u64) as usize];
        self.options[pick].clone()
    }
}

/// Which round of a set a race is, sent with its start.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetRound {
    /// Same for every round of one set.
    pub id: u32,
    /// 1-based.
    pub round: u8,
}

impl SetRound {
    pub fn is_last(&self) -> bool {
        self.round >= ROUNDS
    }
}

/// When a round ends: `CUTOFF` after the first finish (`first`, seconds
/// into the race), and never later than `MAX_ROUND`.
pub fn round_end(go_at: f64, first: Option<f64>) -> f64 {
    let cap = go_at + MAX_ROUND;
    first.map_or(cap, |f| (go_at + f + CUTOFF).min(cap))
}

/// "Lobby phase" lobby value while a set runs: `round:<n>:<mode>`, so people
/// joining mid-set know what's going on.
pub fn phase(round: u8, mode: &str) -> String {
    format!("round:{round}:{mode}")
}

pub fn parse_phase(s: &str) -> Option<(u8, String)> {
    let mut it = s.split(':');
    (it.next()? == "round").then_some(())?;
    let round = it.next()?.parse().ok()?;
    Some((round, it.next()?.to_string()))
}

/// Member value for a vote: `<ballot id>:<mode>`.
pub fn vote_value(ballot: u32, mode: &str) -> String {
    format!("{ballot}:{mode}")
}

pub fn parse_vote(s: &str) -> Option<(u32, String)> {
    let (id, mode) = s.split_once(':')?;
    Some((id.parse().ok()?, mode.to_string()))
}

/// Cleans a chat line: no control characters, trimmed, at most `MAX_CHAT` chars.
pub fn clean_chat(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control()).take(MAX_CHAT).collect();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub const MAX_CHAT: usize = 140;

/// splitmix64: spreads even small, nearby seeds evenly.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests;
