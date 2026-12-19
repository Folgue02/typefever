//! Online standings: who placed where, and how to say it.

use crate::online::Finish;

/// Best first. Finishers come first, ordered by their own time from "go"
/// (by wpm in timed races), not by when their message happened to arrive;
/// then everyone still racing, furthest first.
pub fn rank(rows: &mut [Standing], timed: bool) {
    rows.sort_by(|a, b| {
        let key = |s: &Standing| match s.done {
            Some(f) => (0, if timed { -f.wpm } else { f.seconds }, s.order.unwrap_or(usize::MAX)),
            None => (1, -(s.typed as f32), usize::MAX),
        };
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(ka.2.cmp(&kb.2))
    });
}

/// One line of the online standings.
pub struct Standing {
    pub id: u64,
    pub name: String,
    pub you: bool,
    pub typed: u32,
    pub wpm: f32,
    pub done: Option<Finish>,
    pub gone: bool,
    pub order: Option<usize>,
}


/// 1st, 2nd, 3rd, 4th...
pub fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}
