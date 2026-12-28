//! The game's side of typefever-api (see `docs/backend-api.md`).
//!
//! Finished races go into a queue on disk and a background thread uploads
//! them, so nothing here ever waits on the network or loses a race. Everything
//! is best-effort: without a server the game plays the same.
//!
//! - `types`: what goes over the wire
//! - `asks`: questions the game asks (ranked, leaderboards, ghosts, daily)
//! - `queue`: races waiting on disk
//! - `client`: signing in, asking and uploading, one step at a time (no threads, no
//!   network of its own, so tests can drive it)
//! - `http`: the real network

pub mod asks;
pub mod client;
pub mod http;
pub mod queue;
pub mod types;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::Duration;

use asks::{Answer, Ask, NoAnswer};
use client::{Client, Step};
use queue::{Queue, Queued};
use types::{RaceReceipt, RaceUpload};

/// Where the server lives, for release builds. None: they upload nothing and
/// queue nothing. Stays None until the server is deployed and tested.
const API_URL: Option<&str> = None;
/// Debug builds use a server on this computer.
const DEV_URL: &str = "http://localhost:8080";
/// Ask Steam again if a ticket hasn't come after this long.
const TICKET_WAIT: Duration = Duration::from_secs(15);

/// What the background thread tells the game.
#[derive(Debug)]
pub enum Event {
    /// Get a Steam ticket and hand it to `Backend::ticket`.
    NeedTicket,
    Uploaded(RaceReceipt),
    /// The server won't take this race (its client race id).
    Refused(String),
    /// What came of an `ask`.
    Answered(Ask, Result<Answer, NoAnswer>),
}

enum Command {
    Added(Queued),
    Ticket(String),
    Ask(Ask),
}

struct Running {
    dir: PathBuf,
    steam_id: u64,
    /// The server runs on this computer, in development.
    local: bool,
    commands: Sender<Command>,
    events: Receiver<Event>,
}

/// The handle the game keeps. Off (does nothing) without a server or Steam.
#[derive(Default)]
pub struct Backend(Option<Running>);

impl Backend {
    /// `steam_id` 0 means Steam isn't running.
    pub fn start(steam_id: u64) -> Self {
        let Some(url) = api_url().filter(|_| steam_id != 0) else { return Self::default() };
        let Some(dir) = directories::ProjectDirs::from("", "", "typefever").map(|d| d.data_dir().join("uploads")) else {
            return Self::default();
        };
        let (commands, inbox) = channel();
        let (outbox, events) = channel();
        let queue_dir = dir.clone();
        let local = http::is_local(&url);
        std::thread::spawn(move || {
            let client = Client::new(http::Http::new(&url), Queue::load(queue_dir), steam_id);
            run(client, &inbox, &outbox);
        });
        Self(Some(Running { dir, steam_id, local, commands, events }))
    }

    /// There's a server to talk to (it may still be out of reach).
    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Queues a race. It's on disk when this returns, so closing the game
    /// right after a race doesn't lose it.
    pub fn upload(&self, race: RaceUpload) {
        let Some(r) = &self.0 else { return };
        let item = Queued { steam_id: r.steam_id, race };
        match queue::write(&r.dir, &item) {
            Ok(()) => {
                let _ = r.commands.send(Command::Added(item));
            }
            Err(e) => eprintln!("typefever: could not queue a race for upload: {e}"),
        }
    }

    /// A development server takes the plain Steam id as the ticket. Never
    /// true for a server elsewhere.
    pub fn takes_plain_id(&self) -> bool {
        self.0.as_ref().is_some_and(|r| r.local)
    }

    /// Asks the server something; `Event::Answered` follows within about
    /// a minute, whatever happens. False (and no event) if there's no server.
    pub fn ask(&self, ask: Ask) -> bool {
        self.0.as_ref().is_some_and(|r| r.commands.send(Command::Ask(ask)).is_ok())
    }

    /// Turns it off and deletes this player's waiting races, after their
    /// account was deleted.
    pub fn forget(&mut self) {
        if let Some(r) = self.0.take() {
            queue::clear(&r.dir, r.steam_id);
        }
    }

    /// A Steam ticket, after `Event::NeedTicket`.
    pub fn ticket(&self, ticket: String) {
        if let Some(r) = &self.0 {
            let _ = r.commands.send(Command::Ticket(ticket));
        }
    }

    pub fn poll(&self) -> Vec<Event> {
        self.0.as_ref().map(|r| r.events.try_iter().collect()).unwrap_or_default()
    }
}

/// Debug builds can use another server with `TYPEFEVER_API_URL`, or none if
/// it's empty.
fn api_url() -> Option<String> {
    if !cfg!(debug_assertions) {
        return API_URL.map(String::from);
    }
    let url = std::env::var("TYPEFEVER_API_URL").unwrap_or_else(|_| DEV_URL.into());
    (!url.is_empty()).then_some(url)
}

/// The background thread: works until there's nothing to do, then sleeps
/// until a command or the next retry. Ends when the game drops its handle.
fn run(mut client: Client<http::Http>, inbox: &Receiver<Command>, outbox: &Sender<Event>) {
    let apply = |client: &mut Client<http::Http>, command: Command| match command {
        Command::Added(item) => client.add(item, crate::daily::now()),
        Command::Ticket(t) => client.set_ticket(t),
        Command::Ask(a) => client.ask(a, crate::daily::now()),
    };
    loop {
        // Between uploads too: a question doesn't wait for the whole queue,
        // and turning the server off stops it at once.
        loop {
            match inbox.try_recv() {
                Ok(c) => apply(&mut client, c),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let wait = match client.step(crate::daily::now()) {
            Step::Uploaded(receipt) => {
                let _ = outbox.send(Event::Uploaded(receipt));
                continue;
            }
            Step::Rejected { client_race_id, why } => {
                eprintln!("typefever: the server refused a race: {why}");
                let _ = outbox.send(Event::Refused(client_race_id));
                continue;
            }
            Step::Answered(ask, answer) => {
                let _ = outbox.send(Event::Answered(ask, answer));
                continue;
            }
            Step::NeedTicket => {
                let _ = outbox.send(Event::NeedTicket);
                Some(TICKET_WAIT)
            }
            Step::Wait(secs) => Some(Duration::from_secs(secs)),
            Step::Idle => None,
        };
        let command = match wait {
            Some(d) => match inbox.recv_timeout(d) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(c) => c,
                Err(_) => return,
            },
        };
        apply(&mut client, command);
    }
}
