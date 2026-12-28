//! Online races: lobbies, messages, progress and standings.

use super::*;
use crate::backend::asks::Ask;

impl TypeFever {
    /// Quick match: join or open a casual lobby.
    pub(super) fn quick_match(&mut self, now: f64) {
        if self.is_casual() && self.online.in_lobby() {
            self.ui_sound(UiSound::Select, 1.0);
            self.navigate(Screen::Lobby, Vec2::X, now);
            return;
        }
        if let Some(why) = self.online.unavailable() {
            let why = why.to_string();
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("{why}."), now);
            return;
        }
        self.ui_sound(UiSound::Select, 1.0);
        self.online.quick_match(casual::LOBBY_MODE);
        self.lobby_focus = 0;
        self.navigate(Screen::Lobby, Vec2::X, now);
    }

    pub(super) fn leave_lobby(&mut self, now: f64) {
        self.online.leave();
        self.net = None;
        self.casual_reset();
        self.auto_start_at = None;
        self.ui_sound(UiSound::Back, 1.0);
        self.toast("You left the lobby.", now);
        self.navigate(Screen::Home, -Vec2::X, now);
    }

    /// Mode the lobby races, as the host set it.
    pub(super) fn lobby_mode(&self) -> GameMode {
        self.online
            .lobby_mode()
            .and_then(|m| GameMode::from_id(&m))
            .filter(|m| ONLINE_MODES.contains(m))
            .unwrap_or(GameMode::Classic)
    }

    /// Leader: start `mode` for the squad, from the Play menu.
    pub(super) fn squad_start(&mut self, mode: GameMode, now: f64) {
        if !self.in_squad() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Your squad is just you. Invite friends first.", now);
            return;
        }
        if !self.online.is_host() {
            let leader = self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(|| "the leader".into(), |m| m.name.clone());
            self.ui_sound(UiSound::Back, 0.9);
            self.toast(&format!("Waiting for {leader} to start a race."), now);
            return;
        }
        self.online.set_lobby_mode(mode.id());
        self.host_start_mode(mode, now);
    }

    /// Host: start a race in the lobby's mode.
    pub(super) fn host_start(&mut self, now: f64) {
        let mode = self.lobby_mode();
        self.host_start_mode(mode, now);
    }

    /// Host: start a `mode` race for everyone not in a solo race.
    pub(super) fn host_start_mode(&mut self, mode: GameMode, now: f64) {
        if !self.online.is_host() {
            self.ui_sound(UiSound::Back, 0.9);
            self.toast("Only the leader can start races.", now);
            return;
        }
        if let Some((n, left)) = self.still_racing(now) {
            self.ui_sound(UiSound::Back, 0.9);
            let who = if n == 1 { "1 racer is".to_string() } else { format!("{n} racers are") };
            self.toast(&format!("{who} still typing. The next race can start when they finish, or in {:.0} s.", left.ceil()), now);
            return;
        }
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        let racers: Vec<u64> = self.online.members().iter().filter(|m| !m.busy).map(|m| m.id).collect();
        let skipped = self.online.members().len() - racers.len();
        self.online.send(&Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: None, set: None }, true);
        self.online.set_racing(true);
        self.begin_net_race(race, mode, text, time_limit, &racers, None, now);
        if skipped > 0 {
            let who = if skipped == 1 { "1 racer is" } else { "some racers are" };
            self.toast(&format!("{who} in a solo race and will join the next one."), now);
        }
    }

    /// Squad races: how many others are still typing the last race, and how
    /// long until the leader may start the next one anyway.
    pub(super) fn still_racing(&self, now: f64) -> Option<(usize, f64)> {
        let net = self.net.as_ref().filter(|n| n.round.is_none() && n.set.is_none())?;
        let n = net.racers.iter().filter(|r| r.done.is_none() && !r.gone).count();
        if n == 0 {
            return None;
        }
        // Counted from your own finish (or from now, if you left it).
        let since = if self.race.is_finished() { net.go_at + self.race.elapsed(now) } else { net.go_at };
        let left = since + NEXT_RACE_WAIT - now;
        (left > 0.0).then_some((n, left))
    }

    pub(super) fn leader_name(&self) -> String {
        self.online.members().iter().find(|m| m.id == self.online.host()).map_or_else(|| "the leader".into(), |m| m.name.clone())
    }

    /// Everyone else among `ids`, at the start line.
    pub(super) fn net_racers(&self, ids: &[u64]) -> Vec<NetRacer> {
        let me = self.online.me();
        self.online
            .members()
            .iter()
            .filter(|m| m.id != me && ids.contains(&m.id))
            .map(|m| NetRacer { id: m.id, name: m.name.clone(), typed: 0, wpm: 0.0, done: None, gone: false })
            .collect()
    }

    /// The race `id`, if you're in it or running its clock.
    fn net_race(&mut self, id: u32) -> Option<&mut NetRace> {
        [&mut self.net, &mut self.casual.hosted].into_iter().flatten().find(|n| n.id == id)
    }

    /// Everyone's race starts here, after the countdown.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn begin_net_race(&mut self, id: u32, mode: GameMode, text: String, time_limit: Option<f64>, racers: &[u64], round: Option<custom::Round>, now: f64) {
        // A custom round: join (or start following) its match.
        match &round {
            Some(r) if self.custom_match.as_ref().is_none_or(|m| m.id != r.id) => {
                self.custom_match = Some(custom::Match::from_round(r, mode.id()));
            }
            Some(_) => {}
            None => self.custom_match = None,
        }
        self.round_over_at = None;
        self.ghost = None;
        self.replay_view = None;
        self.auto_start_at = None;
        self.mode = mode;
        self.race_text = text;
        self.race = match time_limit {
            Some(limit) => Race::timed(&self.race_text, limit),
            None => Race::new(&self.race_text),
        };
        self.net = Some(NetRace { round, ..NetRace::new(id, self.net_racers(racers), now) });
        // Your keys are for typing now: nothing may stay open over the race.
        self.casual.hosted = None;
        self.leave_dialog = None;
        self.quit_dialog = false;
        self.account.deleting = None;
        self.code_entry = None;
        self.squad_open = false;
        self.ui_sound(UiSound::Select, 1.1);
        self.set_screen(Screen::Racing, Vec2::Y, now);
    }

    /// After an online race: public lobbies wait on the lobby screen, squads
    /// go back to the squad menu.
    pub(super) fn leave_net_race(&mut self, now: f64) {
        if self.online.visibility() == Visibility::Public && self.online.in_lobby() {
            self.lobby_focus = 0;
            self.navigate(Screen::Lobby, -Vec2::X, now);
        } else if self.in_squad() {
            self.play_path = vec![Group::Squad];
            self.play_selected = 0;
            self.play_page_since = now;
            self.navigate(Screen::Play, -Vec2::X, now);
        } else {
            self.navigate(Screen::Home, -Vec2::X, now);
        }
    }

    /// Proves to the server who you are, for signing in. The only place that
    /// decides what the proof is.
    fn server_ticket(&mut self) {
        if self.backend.takes_plain_id() {
            self.backend.ticket(self.online.me().to_string());
        } else {
            // Arrives later, as `Event::Ticket`.
            self.online.request_ticket();
        }
    }

    /// Steam upkeep, every frame: callbacks, messages, avatars, progress.
    pub(super) fn net_poll(&mut self, ctx: &egui::Context, now: f64) {
        for event in self.backend.poll() {
            match event {
                // It may have been turned off since.
                backend::Event::NeedTicket if !self.backend.is_on() => {}
                backend::Event::NeedTicket => self.server_ticket(),
                backend::Event::Uploaded(r) => {
                    if r.flagged {
                        eprintln!("typefever: the server flagged race {}", r.race_id);
                        if !matches!(self.screen, Screen::Racing) {
                            self.toast("The server couldn't confirm that race, so it won't count or be saved.", now);
                        }
                    }
                    self.connection_seen();
                    self.race_uploaded(&r);
                    self.daily_uploaded(&r, now);
                }
                backend::Event::Refused(id) => self.challenge.refused(&id),
                backend::Event::NotSent(id, why) => {
                    self.challenge.lost(&id);
                    if why == backend::asks::NoAnswer::Offline {
                        self.connection_lost(now);
                    }
                }
                backend::Event::Answered(ask, answer) => {
                    if ask != Ask::Races && answer == Err(backend::asks::NoAnswer::Offline) {
                        self.connection_lost(now);
                    }
                    self.server_answered(&ask, answer, now);
                }
            }
        }
        for event in self.online.poll() {
            match event {
                Event::Entered => {
                    // A new lobby: nothing from the old one carries over.
                    self.net = None;
                    self.casual_reset();
                    self.custom_match = None;
                    self.round_over_at = None;
                    self.level_sent = None;
                    self.ui_sound(UiSound::Select, 1.1);
                    if self.online.is_host() {
                        let text = if self.online.visibility() == Visibility::Public {
                            "Waiting for other racers to join."
                        } else {
                            "Lobby ready. Invite friends or share its code."
                        };
                        self.toast(text, now);
                    } else {
                        self.toast("You joined the lobby.", now);
                    }
                    let public = self.online.visibility() == Visibility::Public;
                    if public && !matches!(self.screen, Screen::Racing | Screen::Lobby) {
                        self.lobby_focus = 0;
                        self.navigate(Screen::Lobby, Vec2::X, now);
                    } else if !public && !self.online.is_host() && !matches!(self.screen, Screen::Racing) {
                        // Joined a friend's squad: show who's in it.
                        self.open_squad(now);
                    }
                }
                Event::Failed(why) => {
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast(&format!("{why}."), now);
                }
                Event::Joined(name) => {
                    self.chat_system(&format!("{name} joined"), now);
                    self.ui_sound(UiSound::Select, 1.2);
                    self.toast(&format!("{name} joined the lobby."), now);
                }
                Event::Left(id, name) => {
                    self.chat_system(&format!("{name} left"), now);
                    for net in [&mut self.net, &mut self.casual.hosted].into_iter().flatten() {
                        net.racers.iter_mut().filter(|r| r.id == id).for_each(|r| r.gone = true);
                    }
                    self.toast(&format!("{name} left the lobby."), now);
                }
                Event::NowHost => self.toast("The host left. You're the host now.", now),
                // Timed from when it arrived, not from this frame: a hidden
                // window gets no frames, and a late "start" would delay
                // your countdown behind everyone else's.
                Event::Ticket(ticket) => self.backend.ticket(ticket),
                Event::Message(from, msg, age) => self.on_message(from, msg, now - age),
            }
        }

        // Avatars: ask Steam again for any that changed or haven't arrived.
        for id in self.online.take_avatar_changes() {
            self.avatars.remove(&id);
            self.avatar_asked.remove(&id);
        }
        let friends_shown = self.invite_open || matches!(self.screen, Screen::Home);
        if friends_shown && now - self.friends_at > 3.0 {
            self.friends = self.online.friends();
            self.friends_at = now;
            self.invite_sel = self.invite_sel.min(self.friends.len().saturating_sub(1));
        }
        if !self.squad_open {
            self.invite_open = false;
        }
        let mut ids: Vec<u64> = self.online.members().iter().map(|m| m.id).collect();
        ids.push(self.online.me());
        if friends_shown {
            ids.extend(self.friends.iter().filter(|f| f.online || self.invite_open).take(40).map(|f| f.id));
        }
        if matches!(self.screen, Screen::Daily)
            && let Some(board) = &self.challenge.board
        {
            ids.extend(board.entries.iter().filter_map(|e| e.steam_id.parse::<u64>().ok()));
        }
        for id in ids {
            if id == 0 || self.avatars.contains_key(&id) || self.avatar_asked.get(&id).is_some_and(|t| now - t < 1.0) {
                continue;
            }
            self.avatar_asked.insert(id, now);
            if let Some(rgba) = self.online.avatar(id).filter(|b| b.len() == 64 * 64 * 4) {
                let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
                self.avatars.insert(id, ctx.load_texture(format!("avatar-{id}"), image, egui::TextureOptions::LINEAR));
            }
        }

        // What you're doing, for friends' home screens.
        let activity = if self.net.as_ref().is_some_and(|n| n.round.is_some()) {
            "In a custom match".to_string()
        } else if self.is_casual() {
            format!("In a casual lobby ({}/{})", self.online.members().len(), online::MAX_MEMBERS)
        } else if self.net.is_some() {
            "Racing their squad".to_string()
        } else if self.racing_now() {
            "Racing solo".to_string()
        } else if self.in_squad() {
            format!("In a squad ({}/{})", self.online.members().len(), online::MAX_MEMBERS)
        } else {
            "In the menus".to_string()
        };
        if activity != self.activity_sent {
            self.online.set_activity(&activity);
            self.activity_sent = activity;
        }

        // Your level and progress, for the others' squad rows.
        if self.online.in_lobby() {
            let (level, progress) = self.history.level();
            let recent = self.history.recent_wpm();
            let key = (level, (progress * 100.0) as u32, recent.map_or(0, |w| w.round() as u32));
            if self.level_sent != Some(key) {
                self.level_sent = Some(key);
                self.online.set_level(level, progress, recent);
            }
        }

        self.custom_setup_sync(now);

        // A profile that never answered.
        if let Some((id, at)) = self.profile_wanted
            && now - at >= PROFILE_WAIT
        {
            self.profile_wanted = None;
            self.ui_sound(UiSound::Back, 0.9);
            let in_lobby = self.online.members().iter().any(|m| m.id == id);
            let text = if in_lobby {
                "Couldn't load their profile. Try again in a moment.".to_string()
            } else {
                let name = self.friends.iter().find(|f| f.id == id).map_or("They", |f| f.name.as_str()).to_string();
                format!("No answer. {name} needs the latest typefever to show profiles outside a lobby.")
            };
            eprintln!("typefever: no profile from {id} after {PROFILE_WAIT} s");
            self.toast(&text, now);
        }

        // Squad races skip whoever is in a solo race.
        let busy = self.net.is_none() && self.racing_now();
        if busy != self.solo_busy && self.online.in_lobby() {
            self.solo_busy = busy;
            self.online.set_busy(busy);
        }

        // Your progress, a few times a second while racing.
        if let Some(net) = &mut self.net
            && now >= net.go_at && !net.quit && !self.race.is_finished() && now - net.last_sent >= 0.1 {
                net.last_sent = now;
                let msg = Msg::Progress { race: net.id, typed: self.race.correct_len() as u32, wpm: self.race.wpm(now) as f32, done: None };
                self.online.send(&msg, false);
            }

        // Your place is final once everyone has finished or left (or after
        // a wait): a faster finisher's message may arrive after your own finish.
        if let Some((at, id)) = self.net.as_ref().and_then(|n| n.unsettled.clone()) {
            let all_in = self.net.as_ref().is_some_and(|n| n.racers.iter().all(|r| r.done.is_some() || r.gone));
            if all_in || now - at > PLACE_WAIT {
                let place = self.standings(now).iter().position(|s| s.you).unwrap_or(0) + 1;
                if let Some(net) = &mut self.net {
                    let place = (place.min(255) as u8, (net.racers.len() + 1).min(255) as u8);
                    net.place = Some(place);
                    net.unsettled = None;
                    self.set_place(&id, place);
                }
            }
        }

        self.custom_upkeep(now);

        // Casual lobbies run themselves: votes, rounds, breaks.
        self.casual_upkeep(now);
    }

    pub(super) fn on_message(&mut self, from: u64, msg: Msg, now: f64) {
        match msg {
            Msg::Start { race, mode, text, time_limit, racers, round, set } => {
                if from != self.online.host() {
                    return;
                }
                if !racers.contains(&self.online.me()) {
                    // In a solo race when it started, or not on a custom match's teams.
                    let text = if round.is_some() {
                        "A custom match is being played. You can join the next match."
                    } else if set.is_some() {
                        "A casual round started. You'll race the next one."
                    } else {
                        "Your squad started a race. You'll join the next one."
                    };
                    self.toast(text, now);
                    return;
                }
                let mode = GameMode::from_id(&mode).unwrap_or(GameMode::Classic);
                self.squad_open = false;
                self.begin_net_race(race, mode, text, time_limit, &racers, round, now);
                if let Some(set) = set {
                    self.casual_started(set, mode);
                }
            }
            Msg::Ballot { ballot, left } => {
                if from == self.online.host() {
                    self.casual_ballot_in(ballot, left, now);
                }
            }
            Msg::NextRound { left } => {
                if from == self.online.host() {
                    self.casual.next = Some(now + left);
                }
            }
            Msg::Chat { text } => self.chat_in(from, &text, now),
            Msg::EndMatch { id } => {
                if from == self.online.host() && self.custom_match.as_ref().is_some_and(|m| m.id == id) {
                    self.match_ended(now, "The leader ended the match.");
                }
            }
            Msg::RoundOver { id, result } => {
                if from == self.online.host() {
                    self.apply_round(id, result, now);
                }
            }
            Msg::Hello | Msg::Here => {}
            Msg::Kick { who } => {
                if from == self.online.host() && who == self.online.me() {
                    self.online.leave();
                    self.net = None;
                    self.squad_open = false;
                    self.ui_sound(UiSound::Back, 0.9);
                    self.toast("The leader removed you from the squad.", now);
                    self.custom_match = None;
                    self.round_over_at = None;
                    if matches!(self.screen, Screen::Lobby | Screen::Racing | Screen::Custom | Screen::Results(_)) {
                        self.navigate(Screen::Home, -Vec2::X, now);
                    }
                }
            }
            Msg::ProfileRequest => {
                eprintln!("typefever: profile asked by {from}, answering");
                let profile = Profile::from_history(&self.username, &self.history).for_sending();
                self.online.send_to(from, &Msg::Profile(Box::new(profile)), true);
            }
            Msg::Profile(profile) => {
                eprintln!("typefever: profile from {from}");
                // Only a fresh answer, and never in the middle of a race.
                let fresh = self.profile_wanted.is_some_and(|(id, at)| id == from && now - at < PROFILE_WAIT);
                if fresh && matches!(self.screen, Screen::Racing) {
                    self.profile_wanted = None;
                } else if fresh {
                    self.profile_wanted = None;
                    self.next_compare = Some(*profile);
                    self.next_compare_id = Some(from);
                    self.squad_open = false;
                    self.ui_sound(UiSound::Select, 1.0);
                    self.navigate(Screen::Stats, Vec2::X, now);
                }
            }
            Msg::Quit { race } => {
                if let Some(net) = self.net_race(race)
                    && let Some(r) = net.racers.iter_mut().find(|r| r.id == from && r.done.is_none())
                {
                    r.gone = true;
                }
            }
            Msg::Progress { race, typed, wpm, done } => {
                let Some(net) = self.net_race(race) else { return };
                if let Some(r) = net.racers.iter_mut().find(|r| r.id == from) {
                    r.typed = typed;
                    r.wpm = wpm;
                    if r.done.is_none() && done.is_some() {
                        r.done = done;
                        net.finished.push(from);
                    }
                }
            }
        }
    }

    /// Everyone in the online race, best first: finishers in finishing order
    /// (by wpm in timed races), then the rest by how far they are.
    pub(super) fn standings(&self, now: f64) -> Vec<Standing> {
        let Some(net) = &self.net else { return Vec::new() };
        let me = self.online.me();
        let timed = self.race.time_limit().is_some();
        let you_done = self.race.result().map(|r| Finish::of(&r));
        let mut rows: Vec<Standing> = std::iter::once(Standing {
            id: me,
            name: self.username.clone(),
            you: true,
            typed: self.race.correct_len() as u32,
            wpm: self.race.wpm(now) as f32,
            done: you_done,
            gone: false,
            order: net.finished.iter().position(|&id| id == me),
        })
        .chain(net.racers.iter().map(|r| Standing {
            id: r.id,
            name: r.name.clone(),
            you: false,
            typed: r.typed,
            wpm: r.wpm,
            done: r.done,
            gone: r.gone,
            order: net.finished.iter().position(|&id| id == r.id),
        }))
        .collect();
        rank(&mut rows, timed);
        rows
    }

    /// In a squad with at least one other player.
    pub(super) fn in_squad(&self) -> bool {
        self.online.in_lobby() && self.online.visibility() == Visibility::Friends && self.online.members().len() > 1
    }

    /// Online: tell the others you finished, and work out your place.
    pub(super) fn finish_online(&mut self, result: &RaceResult, now: f64) -> Option<(u8, u8)> {
        let me = self.online.me();
        let net = self.net.as_mut()?;
        let done = Finish::of(result);
        if !net.finished.contains(&me) {
            net.finished.push(me);
        }
        let msg = Msg::Progress { race: net.id, typed: self.race.correct_len() as u32, wpm: done.wpm, done: Some(done) };
        self.online.send(&msg, true);
        let place = self.standings(now).iter().position(|s| s.you).unwrap_or(0) + 1;
        let racers = self.net.as_ref().map_or(1, |n| n.racers.len() + 1);
        let place = (place.min(255) as u8, racers.min(255) as u8);
        if let Some(net) = &mut self.net {
            net.place = Some(place);
        }
        Some(place)
    }
}

/// An online race in progress, or just finished.
/// Squad races: the leader can start the next race once everyone is done,
/// or this long after the leader finished.
const NEXT_RACE_WAIT: f64 = 45.0;
/// How long a profile request waits for its answer.
pub(super) const PROFILE_WAIT: f64 = 6.0;

pub(super) struct NetRace {
    pub(super) id: u32,
    /// When typing opens, after the countdown.
    pub(super) go_at: f64,
    /// Everyone else, as they were when the race started.
    pub(super) racers: Vec<NetRacer>,
    pub(super) last_sent: f64,
    /// Your (place, racers) once you finish.
    pub(super) place: Option<(u8, u8)>,
    /// When you finished and the id of that race, until the place is settled.
    pub(super) unsettled: Option<(f64, String)>,
    /// Ids in the order they finished, you included.
    pub(super) finished: Vec<u64>,
    /// Set for a custom match round.
    pub(super) round: Option<custom::Round>,
    /// Set for a casual lobby round.
    pub(super) set: Option<casual::SetRound>,
    /// You left this (casual) round with Esc; it runs on without you.
    pub(super) quit: bool,
}

impl NetRace {
    /// Starts after the countdown.
    pub(super) fn new(id: u32, racers: Vec<NetRacer>, now: f64) -> Self {
        Self { id, go_at: now + COUNTDOWN, racers, last_sent: f64::NEG_INFINITY, place: None, unsettled: None, finished: Vec::new(), round: None, set: None, quit: false }
    }
}

pub(super) struct NetRacer {
    pub(super) id: u64,
    pub(super) name: String,
    /// Correct characters so far.
    pub(super) typed: u32,
    pub(super) wpm: f32,
    pub(super) done: Option<Finish>,
    /// Left the lobby mid-race.
    pub(super) gone: bool,
}

