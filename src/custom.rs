//! Custom matches: the squad split into two teams plays a set of rounds.
//! Everyone types the same text each round; the team with the higher
//! average speed takes it. Best of N, total average breaks a tie.

use serde::{Deserialize, Serialize};

/// Round counts the leader can pick.
pub const ROUNDS: [u8; 3] = [1, 3, 5];
/// A round ends this long after its first finisher.
pub const CUTOFF: f64 = 50.0;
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
}

impl Default for Setup {
    fn default() -> Self {
        Self { mode: "classic".into(), rounds: 3, teams: Vec::new() }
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
}

impl Match {
    pub fn from_round(r: &Round, mode: &str) -> Self {
        Self { id: r.id, mode: mode.to_string(), rounds: r.rounds, teams: r.teams.clone(), results: Vec::new() }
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
        let s = self.score();
        let left = self.rounds as usize - self.results.len().min(self.rounds as usize);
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

/// When a round ends for everyone: `CUTOFF` after the first finish (seconds
/// from "go"), and never later than `MAX_ROUND`.
pub fn round_end(go_at: f64, first_finish: Option<f64>) -> f64 {
    let cap = go_at + MAX_ROUND;
    first_finish.map_or(cap, |s| (go_at + s + CUTOFF).min(cap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_players_balance_teams() {
        let s = Setup { teams: vec![(1, 0), (2, 0)], ..Setup::default() };
        assert_eq!(s.teams_for(&[1, 2, 3, 4]), vec![(1, 0), (2, 0), (3, 1), (4, 1)]);
        // Placed players who left are ignored.
        assert_eq!(s.teams_for(&[2, 5]), vec![(2, 0), (5, 1)]);
    }

    #[test]
    fn placing_keeps_the_others() {
        let mut s = Setup::default();
        s.place(&[1, 2, 3], 3, 0);
        assert_eq!(s.teams_for(&[1, 2, 3]), vec![(1, 0), (2, 1), (3, 0)]);
        assert_eq!(s.teams_for(&[1, 2, 3, 4]), vec![(1, 0), (2, 1), (3, 0), (4, 1)]);
    }

    #[test]
    fn shuffle_is_even() {
        let mut s = Setup::default();
        s.shuffle(&[1, 2, 3, 4, 5], 99);
        let a = s.teams.iter().filter(|(_, t)| *t == 0).count();
        assert!(a == 2 || a == 3);
        assert_eq!(s.teams.len(), 5);
    }

    #[test]
    fn rounds_go_to_the_higher_average() {
        let teams = [(1, 0), (2, 0), (3, 1)];
        let r = RoundResult::new(1, &teams, vec![(1, 100.0), (2, 60.0), (3, 90.0)]);
        assert_eq!(r.avg, [80.0, 90.0]);
        assert_eq!(r.winner, Some(1));
        // An empty team averages 0.
        let r = RoundResult::new(1, &teams, vec![(1, 50.0)]);
        assert_eq!(r.winner, Some(0));
    }

    fn played(rounds: u8, avgs: &[[f32; 2]]) -> Match {
        let teams = vec![(1, 0), (2, 1)];
        let mut m = Match { id: 1, mode: "classic".into(), rounds, teams: teams.clone(), results: Vec::new() };
        for (i, a) in avgs.iter().enumerate() {
            m.results.push(RoundResult::new(i as u8 + 1, &teams, vec![(1, a[0]), (2, a[1])]));
        }
        m
    }

    #[test]
    fn best_of_stops_early() {
        let m = played(3, &[[90.0, 80.0]]);
        assert!(!m.is_over());
        assert_eq!(m.next_round(), Some(2));
        let m = played(3, &[[90.0, 80.0], [95.0, 70.0]]);
        assert!(m.is_over());
        assert_eq!(m.winner(), Some(0));
        assert_eq!(m.next_round(), None);
    }

    #[test]
    fn drawn_rounds_fall_back_to_totals() {
        let m = played(1, &[[80.0, 80.0]]);
        assert!(m.is_over());
        assert_eq!(m.winner(), None);
        let m = played(3, &[[90.0, 80.0], [70.0, 85.0], [60.0, 60.0]]);
        assert_eq!(m.score(), [1, 1]);
        assert_eq!(m.winner(), Some(1));
    }

    #[test]
    fn round_end_after_first_finish() {
        assert_eq!(round_end(10.0, Some(40.0)), 100.0);
        assert_eq!(round_end(10.0, None), 310.0);
        assert_eq!(round_end(10.0, Some(290.0)), 310.0);
    }
}
