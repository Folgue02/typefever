//! Your races and replays, which the server keeps. They're loaded when the
//! game connects; a replay is asked for when it's needed.

use super::*;
use crate::backend::asks::{Answer, Ask, NoAnswer};
use crate::backend::types::{RaceKind, RaceReceipt, RaceUpload, StoredRace};
use crate::passages::Deck;

/// What a replay was asked for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ReplayFor {
    /// The details of a race on the stats page.
    Details,
    /// To watch; the race's number, if it's known.
    Watch(Option<usize>),
    /// To race against.
    Ghost,
}

/// A replay you're waiting for.
pub(super) struct ReplayWanted {
    timestamp: u64,
    why: ReplayFor,
    /// Where you asked: elsewhere it's no longer wanted.
    screen: Screen,
}

impl TypeFever {
    /// The races the server has.
    pub(super) fn races_loaded(&mut self, races: Vec<StoredRace>) {
        let ids: HashMap<String, String> = races.iter().map(|r| (r.client_race_id.clone(), r.race_id.clone())).collect();
        self.history.merge(races.into_iter().map(StoredRace::into_record).collect());
        for r in &self.history.records {
            if let Some(race_id) = ids.get(&r.id) {
                self.replays.on_server(r.timestamp, race_id.clone());
            }
        }
        // The texts raced last wait their turn.
        let deck = |timed: bool| {
            let raced: Vec<usize> = self
                .history
                .records
                .iter()
                .filter(|r| GameMode::from_id(&r.mode).is_some_and(|m| if timed { m.time_limit().is_some() } else { m == GameMode::Classic }))
                .filter_map(|r| r.passage)
                .collect();
            Deck::new(self.passages.len(), &raced)
        };
        (self.deck, self.sprint_deck) = (deck(false), deck(true));
        if matches!(self.screen, Screen::Stats) {
            self.refresh_profile();
        }
    }

    /// Nothing of yours is left in memory either.
    pub(super) fn forget_races(&mut self) {
        self.history = History::default();
        self.replays = ReplayStore::default();
        self.results_replay = None;
        self.replay_wanted = None;
        self.refresh_profile();
    }

    /// Sends the race just finished to the server, if it's one it takes.
    pub(super) fn upload(&mut self, id: &str, replay: &Replay) {
        let kind = match &self.net {
            None if self.ghost.is_some() => RaceKind::Ghost,
            None if self.is_daily() => RaceKind::Daily,
            None => RaceKind::Solo,
            Some(n) if n.round.is_some() => RaceKind::Match,
            Some(n) if n.set.is_some() => RaceKind::Casual,
            Some(_) => RaceKind::Squad,
        };
        let Some(mut race) = RaceUpload::new(kind, None, replay) else { return };
        race.client_race_id = id.to_string();
        race.cut = self.race.was_cut();
        if kind == RaceKind::Daily && self.backend.is_on() {
            self.challenge.sent = crate::challenge::Sent::Sending(race.client_race_id.clone());
        }
        self.backend.upload(race);
    }

    pub(super) fn race_uploaded(&mut self, receipt: &RaceReceipt) {
        if let Some(r) = self.history.find(&receipt.client_race_id) {
            r.sent = true;
        }
        self.send_place(&receipt.client_race_id);
    }

    /// Your place in an online race is known.
    pub(super) fn set_place(&mut self, id: &str, place: (u8, u8)) {
        if let Some(r) = self.history.find(id) {
            r.place = Some(place);
        }
        self.send_place(id);
    }

    /// Tells the server your place, once it has the race and the place is final.
    fn send_place(&mut self, id: &str) {
        if self.net.as_ref().is_some_and(|n| n.unsettled.as_ref().is_some_and(|(_, u)| u == id)) {
            return;
        }
        if let Some(r) = self.history.find(id).filter(|r| r.sent)
            && let Some((place, racers)) = r.place
        {
            self.backend.ask(Ask::Place { race: id.to_string(), place, racers });
        }
    }

    // ---- replays

    /// The replay, if it's here. If the server has it, it's asked for and
    /// `why` goes on when it comes. False if there is none.
    pub(super) fn want_replay(&mut self, timestamp: u64, why: ReplayFor) -> bool {
        if self.replays.get(timestamp).is_some() {
            return true;
        }
        let Some(race_id) = self.replays.server_id(timestamp).map(String::from) else { return false };
        let waiting = self.replay_wanted.as_ref().is_some_and(|w| w.timestamp == timestamp);
        if waiting || self.backend.ask(Ask::Replay { race_id }) {
            self.replay_wanted = Some(ReplayWanted { timestamp, why, screen: self.screen.clone() });
            return true;
        }
        false
    }

    /// The replay, if it's here. Else says it's coming, or that it isn't.
    pub(super) fn replay_or_ask(&mut self, timestamp: u64, why: ReplayFor, now: f64) -> Option<Replay> {
        let coming = self.want_replay(timestamp, why);
        let replay = self.replays.get(timestamp).cloned();
        if replay.is_none() {
            self.ui_sound(if coming { UiSound::Move } else { UiSound::Back }, 0.9);
            let text = if coming { "Getting the replay…" } else { "There's no replay of that race." };
            self.toast(text, now);
        }
        replay
    }

    /// One of your replays arrived, or didn't.
    pub(super) fn replay_arrived(&mut self, race_id: &str, answer: &Result<Answer, NoAnswer>, now: f64) {
        let replay = match answer {
            Ok(Answer::Replay(r)) => r.clone().into_replay(),
            _ => None,
        };
        let Some(timestamp) = self.replays.arrived(race_id, replay) else { return };
        let Some(wanted) = self.replay_wanted.take_if(|w| w.timestamp == timestamp) else { return };
        if self.transition.is_some() || !self.screen.is(&wanted.screen) || self.racing_now() {
            return;
        }
        match (self.replays.get(timestamp).is_some(), wanted.why) {
            (_, ReplayFor::Details) => {}
            (true, ReplayFor::Watch(number)) => self.open_replay(timestamp, number, now),
            (true, ReplayFor::Ghost) => self.start_ghost(timestamp, now),
            (false, _) => {
                self.ui_sound(UiSound::Back, 0.9);
                self.toast("Couldn't get that replay. Try again in a moment.", now);
            }
        }
    }
}
