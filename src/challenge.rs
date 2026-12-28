//! The daily challenge: one text for everyone each UTC day, and today's
//! leaderboard. This keeps what the server has told us; asking it is up to the
//! app (`app/daily_page.rs`). Unrelated to the daily goal in `daily.rs`.

use crate::backend::asks::{Answer, Ask, Board, BoardYou, Daily, NoAnswer};
use crate::backend::types::{RaceKind, RaceReceipt};

const DAY: u64 = 86_400;

/// Where your latest run on today's text is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sent {
    #[default]
    Nothing,
    /// On its way, by its client race id.
    Sending(String),
    Counted,
    /// Stored, but it counts nowhere: it looked automated to the server.
    Flagged,
    /// The server wouldn't take it.
    Refused,
    /// The server couldn't be reached, so it doesn't count.
    Lost,
}

#[derive(Clone, Debug, Default)]
pub struct Challenge {
    pub today: Option<Daily>,
    pub board: Option<Board>,
    /// Why the last question got no answer; cleared by the next answer.
    pub problem: Option<NoAnswer>,
    pub sent: Sent,
    /// The challenge you started last. Kept whole: today's may change at
    /// midnight while you type.
    pub racing: Option<Daily>,
    /// UTC day of what's above, by this computer's clock.
    day: u64,
    waiting_text: bool,
    waiting_board: bool,
}

impl Challenge {
    /// Nothing is known about today yet: ask with `refresh`.
    pub fn is_old(&self, now: u64) -> bool {
        self.day != now / DAY
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting_text || self.waiting_board
    }

    /// What to ask the server to be up to date. A new day drops what's here.
    pub fn refresh(&mut self, now: u64) -> Vec<Ask> {
        if self.is_old(now) {
            self.day = now / DAY;
            self.today = None;
            self.board = None;
            self.problem = None;
            self.sent = Sent::Nothing;
        }
        let mut asks = Vec::new();
        // Asked for again each time: around midnight the server's clock may
        // still be on the day before.
        if !self.waiting_text {
            self.waiting_text = true;
            asks.push(Ask::Daily);
        }
        if !self.waiting_board {
            self.waiting_board = true;
            asks.push(Ask::DailyBoard);
        }
        asks
    }

    /// Takes an answer meant for the challenge; others are ignored.
    pub fn answered(&mut self, ask: &Ask, answer: Result<Answer, NoAnswer>) {
        match ask {
            Ask::Daily => self.waiting_text = false,
            Ask::DailyBoard => self.waiting_board = false,
            _ => return,
        }
        match answer {
            Ok(Answer::Daily(d)) => {
                self.today = Some(d);
                self.problem = None;
            }
            Ok(Answer::Board(b)) => {
                self.board = Some(b);
                self.problem = None;
            }
            Ok(_) => {}
            // What we already have stays: it's better than nothing.
            Err(why) => self.problem = Some(why),
        }
    }

    /// The server has a race. True if it was your run on today's text, so the
    /// leaderboard has changed.
    pub fn uploaded(&mut self, r: &RaceReceipt) -> bool {
        let ours = self.sent == Sent::Sending(r.client_race_id.clone());
        if ours {
            self.sent = if r.flagged {
                Sent::Flagged
            } else if Self::was_late(r) {
                Sent::Nothing
            } else {
                Sent::Counted
            };
        }
        ours
    }

    /// A daily run stored as another kind reached the server after its day.
    /// Only for receipts of daily runs.
    pub fn was_late(r: &RaceReceipt) -> bool {
        r.kind.is_some_and(|k| k != RaceKind::Daily)
    }

    pub fn refused(&mut self, client_race_id: &str) {
        if self.sent == Sent::Sending(client_race_id.into()) {
            self.sent = Sent::Refused;
        }
    }

    pub fn lost(&mut self, client_race_id: &str) {
        if self.sent == Sent::Sending(client_race_id.into()) {
            self.sent = Sent::Lost;
        }
    }

    /// Your place, when it's below the rows the board shows.
    pub fn you_below(&self) -> Option<&BoardYou> {
        let board = self.board.as_ref()?;
        board.you.as_ref().filter(|y| board.entries.last().is_none_or(|last| y.place > last.place))
    }
}

/// Until the next text, at midnight UTC: "5 h 12 min".
pub fn time_left(now: u64) -> String {
    let mins = (DAY - now % DAY).div_ceil(60);
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// "2026-12-28" as "Dec 28"; anything else as it came.
pub fn day_label(day: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = day.split('-').skip(1).map(|p| p.parse::<usize>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(m @ 1..=12), Some(d)) => format!("{} {d}", MONTHS[m - 1]),
        _ => day.to_string(),
    }
}
