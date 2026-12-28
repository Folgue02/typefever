//! What a race meant: a new best, a beaten ghost, faster than usual, a badge.
//! Worked out from the history before the race, so the results can say it.

use crate::history::{level_of, RaceRecord, MATCH_MODE};
use crate::modes::GameMode;
use crate::profile::BadgeKind;

/// "Usual" is the average of this many of your latest races in the mode.
const USUAL_OF: usize = 10;
/// With fewer races than this there's no "usual" yet.
const USUAL_MIN: usize = 3;
/// Less than this many wpm off your usual is just your usual.
const SAME_WPM: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usual {
    pub wpm: f64,
    /// 0..1
    pub accuracy: f64,
}

/// How far ahead of the ghost you finished; negative when it won.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gap {
    Seconds(f64),
    /// Timed races end together, so speed decides.
    Wpm(f64),
}

impl Gap {
    fn value(self) -> f64 {
        match self {
            Gap::Seconds(v) | Gap::Wpm(v) => v,
        }
    }

    fn label(self) -> String {
        match self {
            Gap::Seconds(v) => format!("{:.1} s", v.abs()),
            Gap::Wpm(v) => format!("{:.0} wpm", v.abs()),
        }
    }

    fn is_tie(self) -> bool {
        match self {
            Gap::Seconds(v) => v.abs() < 0.05,
            Gap::Wpm(v) => v.abs() < 0.5,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recap {
    pub wpm: f64,
    pub accuracy: f64,
    /// Mode name for sentences: "Classic", "Sprint 30s".
    pub mode: String,
    /// First race in this mode.
    pub first: bool,
    /// The mode's best before this race, if this race beat it.
    pub beaten_best: Option<f64>,
    pub usual: Option<Usual>,
    pub ghost: Option<Gap>,
    pub badges: Vec<BadgeKind>,
    /// The level this race took you to, if it did.
    pub level_up: Option<u32>,
}

impl Recap {
    /// `before` is the history up to this race, without it.
    pub fn new(before: &[RaceRecord], race: &RaceRecord, ghost: Option<Gap>) -> Recap {
        let mode = GameMode::from_id(&race.mode);
        // Training and custom match rounds set no bests.
        let sets_bests = race.mode != MATCH_MODE && !mode.is_some_and(|m| m.is_training());
        let same: Vec<&RaceRecord> = before.iter().filter(|r| r.mode == race.mode).collect();
        let best = same.iter().map(|r| r.wpm).reduce(f64::max);
        let last = &same[same.len().saturating_sub(USUAL_OF)..];
        let mean = |f: fn(&RaceRecord) -> f64| last.iter().map(|r| f(r)).sum::<f64>() / last.len() as f64;

        let mut after = before.to_vec();
        after.push(race.clone());
        let level = |rs: &[RaceRecord]| level_of(crate::history::xp_of(rs)).0;
        let now = level(&after);
        Recap {
            wpm: race.wpm,
            accuracy: race.accuracy,
            mode: mode.map_or("this mode", |m| m.label()).trim_end_matches(" race").to_string(),
            first: same.is_empty(),
            beaten_best: best.filter(|&b| sets_bests && race.wpm > b),
            usual: (last.len() >= USUAL_MIN).then(|| Usual { wpm: mean(|r| r.wpm), accuracy: mean(|r| r.accuracy) }),
            ghost,
            badges: BadgeKind::ALL.into_iter().filter(|b| b.earned(&after) && !b.earned(before)).collect(),
            level_up: (now > level(before)).then_some(now),
        }
    }

    pub fn beat_ghost(&self) -> bool {
        self.ghost.is_some_and(|g| !g.is_tie() && g.value() > 0.0)
    }

    /// Worth a trophy: a new best, or a beaten ghost.
    pub fn is_win(&self) -> bool {
        self.beaten_best.is_some() || self.beat_ghost()
    }

    /// The race in a few words.
    pub fn headline(&self) -> String {
        if let Some(g) = self.ghost {
            return if g.is_tie() {
                "Dead heat with the ghost".into()
            } else if g.value() > 0.0 {
                format!("You beat the ghost by {}", g.label())
            } else {
                format!("The ghost won by {}", g.label())
            };
        }
        if self.beaten_best.is_some() {
            return "New personal best".into();
        }
        if self.first {
            return format!("First {} race done", self.mode);
        }
        match self.usual.map(|u| self.wpm - u.wpm) {
            Some(d) if d >= SAME_WPM => format!("{d:.0} wpm over your usual"),
            Some(d) if d <= -SAME_WPM => format!("{:.0} wpm under your usual", -d),
            Some(_) => "Right at your usual speed".into(),
            None => "Race finished".into(),
        }
    }

    /// The line under it.
    pub fn detail(&self) -> String {
        if let Some(old) = self.beaten_best {
            return if self.ghost.is_some() {
                format!("And a new best in {}, up from {old:.0} wpm", self.mode)
            } else {
                format!("{:.1} wpm faster than your old best in {} ({old:.0})", self.wpm - old, self.mode)
            };
        }
        if self.first {
            return "This is the speed to beat next time".into();
        }
        let Some(u) = self.usual else {
            return format!("A few more in {} and you'll see how you compare with your usual", self.mode);
        };
        let cleaner = (self.accuracy - u.accuracy) * 100.0;
        if self.wpm < u.wpm - SAME_WPM && cleaner >= 0.5 {
            return format!("Slower but cleaner: accuracy up {cleaner:.1}");
        }
        format!("Your last races in {} average {:.0} wpm", self.mode, u.wpm)
    }
}
