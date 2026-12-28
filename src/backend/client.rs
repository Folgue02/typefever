//! Signing in, answering the game's questions and uploading, one step per call. Time (unix seconds) is passed
//! in and the network is a trait, so tests need neither.

use std::collections::VecDeque;

use super::asks::{Answer, Ask, NoAnswer};
use super::queue::{Queue, Queued};
use super::types::{GAME_VERSION, Problem, RaceReceipt, SignIn, SignedIn, version_less};

pub struct Reply {
    pub status: u16,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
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
    /// Something failed; try again in this many seconds.
    Wait(u64),
    Uploaded(RaceReceipt),
    /// The server won't take this race, ever: it's off the queue.
    Rejected { client_race_id: String, why: String },
    /// What came of a question (`ask`).
    Answered(Ask, Result<Answer, NoAnswer>),
}

const FIRST_WAIT: u64 = 30;
const LONGEST_WAIT: u64 = 3600;
/// Between tries of a ranked race whose match is still open.
const URGENT_WAIT: u64 = 5;
/// The player is waiting for these: say so if there's no answer by now.
const ASK_LIMIT: u64 = 20;

pub struct Client<T> {
    transport: T,
    pub queue: Queue,
    /// Questions, and when each was asked. They go before uploads.
    asks: VecDeque<(Ask, u64)>,
    steam_id: u64,
    ticket: Option<String>,
    /// Kept in memory only, never on disk. It's used until the server says
    /// it's expired (401): the player's clock may be wrong, the server's isn't.
    token: Option<String>,
    /// The token has worked at least once.
    token_proven: bool,
    /// This version is too old for the server: races wait for an update.
    outdated: bool,
    failures: u32,
    retry_at: u64,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, queue: Queue, steam_id: u64) -> Self {
        Self { transport, queue, asks: VecDeque::new(), steam_id, ticket: None, token: None, token_proven: false, outdated: false, failures: 0, retry_at: 0 }
    }

    pub fn set_ticket(&mut self, ticket: String) {
        self.ticket = Some(ticket);
    }

    /// A race just queued. An urgent one doesn't sit out an earlier wait.
    pub fn add(&mut self, item: Queued, now: u64) {
        if item.is_urgent(now) {
            self.retry_at = 0;
        }
        self.queue.add(item);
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
        if self.asks.is_empty() {
            if self.queue.next(self.steam_id, now).is_none() {
                return Step::Idle;
            }
            if now < self.retry_at {
                // A clock set back mustn't stop uploads for longer than a wait.
                self.retry_at = self.retry_at.min(now + LONGEST_WAIT);
                return Step::Wait(self.retry_at - now);
            }
        }
        if self.token.is_none() {
            // A ticket works once.
            let Some(ticket) = self.ticket.take() else { return Step::NeedTicket };
            if let Err(why) = self.sign_in(&ticket) {
                eprintln!("typefever: could not sign in to the server: {why}");
                let wait = self.fail(now);
                return if self.asks.is_empty() { wait } else { self.give_up(NoAnswer::Offline) };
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

    /// Drops the oldest question, if there is one.
    fn give_up(&mut self, why: NoAnswer) -> Step {
        self.asks.pop_front().map_or(Step::Idle, |(ask, _)| Step::Answered(ask, Err(why)))
    }

    fn answer(&mut self, ask: Ask, since: u64) -> Step {
        let Some((method, path, body)) = ask.request() else {
            return Step::Answered(ask, Err(NoAnswer::Refused("INVALID_ID".into())));
        };
        let result = match self.transport.send(&Call { method, path: &path, body: body.as_deref(), large: ask == Ask::Export }, self.token.as_deref()) {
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
        self.queue.clear(self.steam_id);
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

    fn upload(&mut self, now: u64) -> Step {
        let Some(item) = self.queue.next(self.steam_id, now) else { return Step::Idle };
        let id = item.race.client_race_id.clone();
        let body = match serde_json::to_string(&item.race) {
            Ok(b) => b,
            Err(e) => {
                self.queue.remove(&id);
                return Step::Rejected { client_race_id: id, why: e.to_string() };
            }
        };
        let Ok(reply) = self.transport.send(&Call::post("/v1/races", &body), self.token.as_deref()) else {
            return self.fail(now);
        };
        match reply.status {
            200..300 => match serde_json::from_str::<RaceReceipt>(&reply.body) {
                Ok(mut receipt) => {
                    self.queue.remove(&id);
                    receipt.client_race_id = id;
                    self.token_proven = true;
                    self.failures = 0;
                    Step::Uploaded(receipt)
                }
                // Not our server's answer. Sending it again is safe.
                Err(_) => self.fail(now),
            },
            401 => {
                self.token = None;
                // Expired: sign in again. A brand new token refused means
                // something else is wrong, so don't hammer the server.
                if std::mem::take(&mut self.token_proven) { Step::NeedTicket } else { self.fail(now) }
            }
            // The race itself is wrong, and always will be.
            s if refused_for_good(s, &problem(&reply).code) => {
                self.queue.remove(&id);
                Step::Rejected { client_race_id: id, why: describe(&reply) }
            }
            _ => {
                self.queue.move_to_back(&id);
                self.fail(now)
            }
        }
    }

    /// Waits twice as long after each failure in a row, up to an hour.
    fn fail(&mut self, now: u64) -> Step {
        let urgent = self.queue.next(self.steam_id, now).is_some_and(|q| q.is_urgent(now));
        let wait = if urgent { URGENT_WAIT } else { (FIRST_WAIT << self.failures.min(10)).min(LONGEST_WAIT) };
        self.failures += 1;
        self.retry_at = now + wait;
        Step::Wait(wait)
    }
}

/// Our server gives a code with every no. A 4xx without one came from something
/// else (a proxy, a wrong address), except 413, which can come before our code.
fn refused_for_good(status: u16, code: &str) -> bool {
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
