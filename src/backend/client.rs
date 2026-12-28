//! Signing in, answering the game's questions and uploading, one step per call. Time (unix seconds) is passed
//! in and the network is a trait, so tests need neither.

use std::collections::VecDeque;

use super::asks::{Answer, Ask, NoAnswer};
use super::types::{GAME_VERSION, Problem, RaceReceipt, RaceUpload, SignIn, SignedIn, version_less};

pub struct Reply {
    pub status: u16,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// One request.
pub struct Call<'a> {
    pub method: Method,
    pub path: &'a str,
    pub body: Option<&'a str>,
    /// The answer may be large, and slow to come.
    pub large: bool,
}

impl<'a> Call<'a> {
    fn post(path: &'a str, body: &'a str) -> Self {
        Self { method: Method::Post, path, body: Some(body), large: false }
    }
}

pub trait Transport {
    /// Err only when no answer came back; any status is an answer.
    fn send(&self, call: &Call, token: Option<&str>) -> Result<Reply, String>;
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// Nothing to do until a race is added.
    Idle,
    /// Needs a Steam ticket (`set_ticket`) to go on.
    NeedTicket,
    /// A race didn't get through; it's tried again in this many seconds.
    Wait(u64),
    Uploaded(RaceReceipt),
    /// The server won't take this race.
    Rejected { client_race_id: String, why: String },
    /// The server couldn't be reached. The race isn't kept for later.
    NotSent { client_race_id: String, why: NoAnswer },
    /// What came of a question (`ask`).
    Answered(Ask, Result<Answer, NoAnswer>),
}

/// Steam gives a ticket within this, or the races waiting for it aren't sent.
const TICKET_LIMIT: u64 = 20;
/// Seconds before each new try of a race: enough for a short connection drop.
/// After the last one it's given up.
const RETRIES: [u64; 2] = [2, 4];
/// The player is waiting for these: say so if there's no answer by now.
const ASK_LIMIT: u64 = 20;

pub struct Client<T> {
    transport: T,
    /// Races to send, in memory only.
    races: VecDeque<RaceUpload>,
    /// How often the oldest race has failed, and when it may go again.
    failures: usize,
    retry_at: u64,
    /// Questions, and when each was asked. They go before races.
    asks: VecDeque<(Ask, u64)>,
    steam_id: u64,
    ticket: Option<String>,
    /// Since when races have been held up for a ticket.
    ticket_wanted: Option<u64>,
    /// Kept in memory only, never on disk. It's used until the server says
    /// it's expired (401): the player's clock may be wrong, the server's isn't.
    token: Option<String>,
    /// The token has worked at least once.
    token_proven: bool,
    /// This version is too old for the server: it takes no races.
    outdated: bool,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, steam_id: u64) -> Self {
        Self { transport, races: VecDeque::new(), failures: 0, retry_at: 0, asks: VecDeque::new(), steam_id, ticket: None, ticket_wanted: None, token: None, token_proven: false, outdated: false }
    }

    pub fn set_ticket(&mut self, ticket: String) {
        self.ticket = Some(ticket);
    }

    pub fn add(&mut self, race: RaceUpload) {
        self.races.push_back(race);
    }

    pub fn ask(&mut self, ask: Ask, now: u64) {
        self.asks.push_back((ask, now));
    }

    /// Does the next thing: at most one sign-in, and one question or upload.
    pub fn step(&mut self, now: u64) -> Step {
        if self.asks.front().is_some_and(|&(_, since)| now.abs_diff(since) >= ASK_LIMIT) {
            return self.give_up(NoAnswer::Offline);
        }
        if self.outdated {
            return self.give_up(NoAnswer::Outdated);
        }
        if self.asks.is_empty() && self.races.is_empty() {
            return Step::Idle;
        }
        if self.asks.is_empty() && now < self.retry_at {
            // A clock set back mustn't make it wait longer.
            let wait = (self.retry_at - now).min(RETRIES[RETRIES.len() - 1]);
            self.retry_at = now + wait;
            return Step::Wait(wait);
        }
        if self.token.is_none() {
            // A ticket works once.
            let Some(ticket) = self.ticket.take() else {
                if !self.races.is_empty() && now.abs_diff(*self.ticket_wanted.get_or_insert(now)) >= TICKET_LIMIT {
                    return self.drop_race(NoAnswer::Offline);
                }
                return Step::NeedTicket;
            };
            self.ticket_wanted = None;
            if let Err(why) = self.sign_in(&ticket) {
                eprintln!("typefever: could not sign in to the server: {why}");
                return if self.asks.is_empty() { self.race_failed(now) } else { self.give_up(NoAnswer::Offline) };
            }
            if self.outdated {
                return self.give_up(NoAnswer::Outdated);
            }
        }
        match self.asks.pop_front() {
            Some((ask, since)) => self.answer(ask, since),
            None => self.upload(now),
        }
    }

    /// Drops the oldest question, or without one the oldest race.
    fn give_up(&mut self, why: NoAnswer) -> Step {
        match self.asks.pop_front() {
            Some((ask, _)) => Step::Answered(ask, Err(why)),
            None => self.drop_race(why),
        }
    }

    /// The oldest race is done with, whatever came of it.
    fn take_race(&mut self) -> Option<RaceUpload> {
        self.failures = 0;
        self.retry_at = 0;
        self.races.pop_front()
    }

    /// It didn't get through: try again in a moment, or give it up.
    fn race_failed(&mut self, now: u64) -> Step {
        let Some(&wait) = RETRIES.get(self.failures) else { return self.drop_race(NoAnswer::Offline) };
        self.failures += 1;
        self.retry_at = now + wait;
        Step::Wait(wait)
    }

    fn drop_race(&mut self, why: NoAnswer) -> Step {
        let race = self.take_race();
        if self.races.is_empty() {
            self.ticket_wanted = None;
        }
        race.map_or(Step::Idle, |r| Step::NotSent { client_race_id: r.client_race_id, why })
    }

    fn answer(&mut self, ask: Ask, since: u64) -> Step {
        let Some((method, path, body)) = ask.request() else {
            return Step::Answered(ask, Err(NoAnswer::Refused("INVALID_ID".into())));
        };
        let result = match self.transport.send(&Call { method, path: &path, body: body.as_deref(), large: matches!(ask, Ask::Export | Ask::Races) }, self.token.as_deref()) {
            Err(_) => Err(NoAnswer::Offline),
            Ok(r) => match r.status {
                200..300 => {
                    self.token_proven = true;
                    let answer = ask.read(&r.body).ok_or(NoAnswer::Offline);
                    if ask == Ask::DeleteAccount && answer.is_ok() {
                        self.forget_account();
                    }
                    answer
                }
                401 => {
                    self.token = None;
                    if std::mem::take(&mut self.token_proven) {
                        // Expired: ask again once signed in.
                        self.asks.push_front((ask, since));
                        return Step::NeedTicket;
                    }
                    Err(NoAnswer::Offline)
                }
                429 | 500.. => Err(NoAnswer::Offline),
                _ => Err(NoAnswer::Refused(problem(&r).code)),
            },
        };
        Step::Answered(ask, result)
    }

    /// The account is gone. Anything still sent would sign in again and make
    /// a new one, so nothing is: what was waiting is dropped, unanswered.
    fn forget_account(&mut self) {
        self.token = None;
        self.ticket = None;
        self.asks.clear();
        self.races.clear();
        self.failures = 0;
        self.retry_at = 0;
        self.ticket_wanted = None;
    }

    fn sign_in(&mut self, ticket: &str) -> Result<(), String> {
        let body = serde_json::to_string(&SignIn { ticket, game_version: GAME_VERSION }).map_err(|e| e.to_string())?;
        let reply = self.transport.send(&Call::post("/v1/auth/steam", &body), None)?;
        if !(200..300).contains(&reply.status) {
            return Err(describe(&reply));
        }
        let ok: SignedIn = serde_json::from_str(&reply.body).map_err(|e| format!("unexpected answer: {e}"))?;
        if ok.player.steam_id != self.steam_id.to_string() {
            return Err("the server signed in a different player".into());
        }
        self.outdated = ok.min_game_version.is_some_and(|min| version_less(GAME_VERSION, &min));
        self.token = Some(ok.access_token);
        self.token_proven = false;
        Ok(())
    }

    /// Sends the oldest race. Sending it again is safe: the server knows it by
    /// its client race id.
    fn upload(&mut self, now: u64) -> Step {
        let Some(race) = self.races.front() else { return Step::Idle };
        let id = race.client_race_id.clone();
        let body = match serde_json::to_string(race) {
            Ok(b) => b,
            Err(e) => {
                self.take_race();
                return Step::Rejected { client_race_id: id, why: e.to_string() };
            }
        };
        let Ok(reply) = self.transport.send(&Call::post("/v1/races", &body), self.token.as_deref()) else {
            return self.race_failed(now);
        };
        match reply.status {
            200..300 => match serde_json::from_str::<RaceReceipt>(&reply.body) {
                Ok(mut receipt) => {
                    self.take_race();
                    receipt.client_race_id = id;
                    self.token_proven = true;
                    Step::Uploaded(receipt)
                }
                // Not our server's answer.
                Err(_) => self.race_failed(now),
            },
            401 => {
                self.token = None;
                // Expired: sign in again. A brand new token refused means
                // something else is wrong.
                if std::mem::take(&mut self.token_proven) { Step::NeedTicket } else { self.drop_race(NoAnswer::Offline) }
            }
            s if refused(s, &problem(&reply).code) => {
                self.take_race();
                Step::Rejected { client_race_id: id, why: describe(&reply) }
            }
            _ => self.race_failed(now),
        }
    }
}

/// Our server gives a code with every no. A 4xx without one came from something
/// else (a proxy, a wrong address), except 413, which can come before our code.
fn refused(status: u16, code: &str) -> bool {
    match status {
        401 | 408 | 429 => false,
        413 => true,
        400..500 => !code.is_empty(),
        _ => false,
    }
}

fn describe(reply: &Reply) -> String {
    let p = problem(reply);
    format!("{} {} {}", reply.status, p.code, p.detail).trim_end().to_string()
}

fn problem(reply: &Reply) -> Problem {
    serde_json::from_str(&reply.body).unwrap_or_default()
}
