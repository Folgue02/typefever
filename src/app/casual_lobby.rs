//! Casual lobbies: no visible owner. Players vote on the next mode, race it
//! for `casual::ROUNDS` rounds, then vote again; a chat runs alongside.
//! The Steam lobby owner's game runs the clock without anyone seeing it.

use super::*;
use crate::widgets::GlassFrame;

/// Casual lobby state, as this player knows it.
#[derive(Default)]
pub(super) struct CasualLobby {
    /// The open vote and when it closes (local time).
    pub(super) ballot: Option<(casual::Ballot, f64)>,
    /// Clock runner: when the ballot was last sent out.
    pub(super) ballot_sent: f64,
    /// The set being played (or last played) and its mode.
    pub(super) set: Option<(casual::SetRound, GameMode)>,
    /// When the next round (or the next vote) starts, during a break.
    pub(super) next: Option<f64>,
    /// Clock runner: the race already scored, so each is scored once.
    pub(super) scored: Option<u32>,
    /// Clock runner: a round the others race while you're in a solo race.
    pub(super) hosted: Option<NetRace>,
    /// Keyboard selection in the vote.
    pub(super) sel: usize,
    /// The keys are on the player list (else on the vote).
    pub(super) on_players: bool,
    /// Selected row in the player list (ranked order).
    pub(super) player: usize,
    pub(super) chat: Vec<ChatLine>,
    pub(super) chat_input: String,
    /// Focus the chat box on the next frame.
    pub(super) chat_focus: bool,
}

pub(super) struct ChatLine {
    /// 0 for lobby notices ("Marta joined").
    pub(super) from: u64,
    pub(super) name: String,
    pub(super) text: String,
}

/// Lines kept in the chat.
const CHAT_KEEP: usize = 80;

impl TypeFever {
    /// In a public (casual) lobby.
    pub(super) fn is_casual(&self) -> bool {
        self.online.in_lobby() && self.online.visibility() == Visibility::Public
    }

    pub(super) fn casual_reset(&mut self) {
        self.casual = CasualLobby::default();
    }

    /// A casual round started (sent by the clock runner, or started here).
    pub(super) fn casual_started(&mut self, set: casual::SetRound, mode: GameMode) {
        if let Some(net) = &mut self.net {
            net.set = Some(set.clone());
        }
        self.casual.set = Some((set, mode));
        self.casual.ballot = None;
        self.casual.next = None;
    }

    /// The clock runner says a vote is open.
    pub(super) fn casual_ballot_in(&mut self, ballot: casual::Ballot, left: f64, now: f64) {
        let fresh = self.casual.ballot.as_ref().is_none_or(|(b, _)| b.id != ballot.id);
        self.casual.ballot = Some((ballot, now + left.max(0.0)));
        self.casual.next = None;
        if fresh {
            self.casual.sel = 0;
            self.casual.set = None;
            // Back from the last round's results to vote.
            if matches!(self.screen, Screen::Results(_)) {
                self.navigate(Screen::Lobby, -Vec2::X, now);
            }
        }
    }

    /// Clock runner: open a vote.
    fn casual_open_ballot(&mut self, now: f64) {
        let ballot = casual::Ballot::new(rand::random(), rand::random());
        self.online.send(&Msg::Ballot { ballot: ballot.clone(), left: casual::VOTE }, true);
        self.online.set_lobby_value("phase", "vote");
        self.casual.ballot_sent = now;
        self.casual_ballot_in(ballot, casual::VOTE, now);
    }

    /// Clock runner: start a round of `mode` for everyone in the lobby.
    pub(super) fn casual_start_round(&mut self, mode: GameMode, set: casual::SetRound, now: f64) {
        let text = self.text_for(mode);
        let race: u32 = rand::random();
        let time_limit = mode.time_limit();
        // Whoever is in a solo race sits this round out instead of losing it,
        // and so do you.
        let me = self.online.me();
        let solo = self.net.is_none() && self.racing_now();
        let racers: Vec<u64> = self.online.members().iter().filter(|m| if m.id == me { !solo } else { !m.busy }).map(|m| m.id).collect();
        if racers.is_empty() {
            self.casual.set = None;
            self.casual_open_ballot(now);
            return;
        }
        let msg = Msg::Start { race, mode: mode.id().to_string(), text: text.clone(), time_limit, racers: racers.clone(), round: None, set: Some(set.clone()) };
        self.online.send(&msg, true);
        self.online.set_lobby_value("phase", &casual::phase(set.round, mode.id()));
        if solo {
            let others = self.net_racers(&racers);
            self.casual.hosted = Some(NetRace { set: Some(set.clone()), quit: true, ..NetRace::new(race, others, now) });
            self.toast("A casual round started. You'll race the next one.", now);
        } else {
            self.begin_net_race(race, mode, text, time_limit, &racers, None, now);
        }
        self.casual_started(set, mode);
    }

    /// Every frame. Only the lobby owner's game acts: it scores rounds,
    /// runs the breaks and the vote, and starts rounds.
    pub(super) fn casual_upkeep(&mut self, now: f64) {
        if !self.is_casual() || !self.online.is_host() {
            return;
        }
        let players = self.online.members().len();

        // A round running: wait for everyone, or the cutoff.
        let open = |n: &&NetRace| n.set.is_some() && self.casual.scored != Some(n.id);
        if let Some(net) = self.net.as_ref().filter(open).or(self.casual.hosted.as_ref().filter(open)) {
            let in_it = self.net.as_ref().is_some_and(|n| n.id == net.id);
            let me_done = !in_it || self.race.is_finished() || net.quit;
            let all_in = net.racers.iter().all(|r| r.done.is_some() || r.gone);
            let end = if in_it {
                self.round_end().unwrap_or(f64::INFINITY)
            } else {
                casual::round_end(net.go_at, net.racers.iter().filter_map(|r| r.done.map(|f| f64::from(f.seconds))).reduce(f64::min))
            };
            if (me_done && all_in) || now > end + PLACE_WAIT {
                self.casual.scored = Some(net.id);
                self.casual.next = Some(now + casual::BREAK);
                self.online.send(&Msg::NextRound { left: casual::BREAK }, true);
            }
            return;
        }

        // The break after a round: next round, or back to voting.
        if let Some(at) = self.casual.next {
            if now >= at {
                self.casual.next = None;
                match self.casual.set.clone() {
                    Some((set, mode)) if !set.is_last() && players >= 2 => {
                        self.casual_start_round(mode, casual::SetRound { id: set.id, round: set.round + 1 }, now);
                    }
                    _ => {
                        self.casual.set = None;
                        self.casual_open_ballot(now);
                    }
                }
            }
            return;
        }

        // Alone: the vote is open, but its clock waits for a second racer
        // (a round can't start with one person).
        if players < 2 {
            match self.casual.ballot.clone() {
                None => self.casual_open_ballot(now),
                Some((ballot, _)) => {
                    self.casual.ballot = Some((ballot.clone(), now + casual::VOTE));
                    if now - self.casual.ballot_sent >= 1.0 {
                        self.casual.ballot_sent = now;
                        self.online.send(&Msg::Ballot { ballot, left: casual::VOTE }, false);
                    }
                }
            }
            return;
        }
        match self.casual.ballot.clone() {
            None => self.casual_open_ballot(now),
            Some((ballot, ends)) if now >= ends => {
                let votes: Vec<(u32, String)> = self.online.members().iter().filter_map(|m| m.vote.clone()).collect();
                let mode = GameMode::from_id(&ballot.winner(&votes, rand::random())).unwrap_or(GameMode::Classic);
                self.casual_start_round(mode, casual::SetRound { id: rand::random(), round: 1 }, now);
            }
            // Again every second, for anyone who just joined.
            Some((ballot, ends)) if now - self.casual.ballot_sent >= 1.0 => {
                self.casual.ballot_sent = now;
                self.online.send(&Msg::Ballot { ballot, left: ends - now }, false);
            }
            Some(_) => {}
        }
    }

    /// Vote for option `i` of the open ballot.
    fn casual_vote(&mut self, i: usize, now: f64) {
        let Some((ballot, ends)) = &self.casual.ballot else { return };
        let Some(mode) = ballot.options.get(i).cloned() else { return };
        if now >= *ends {
            return;
        }
        let id = ballot.id;
        self.casual.sel = i;
        self.casual.on_players = false;
        self.online.set_vote(id, &mode);
        self.ui_sound(UiSound::Select, 1.0 + 0.06 * i as f64);
    }

    /// One line on where the set stands, for the race and results screens.
    pub(super) fn casual_line(&self, now: f64) -> Option<String> {
        let (set, mode) = self.casual.set.as_ref()?;
        let mut line = format!("{}  {}   ·   round {} of {}", mode.glyph(), mode.label(), set.round, casual::ROUNDS);
        match self.casual.next {
            Some(at) if set.is_last() => line += &format!("   ·   next vote in {:.0} s", (at - now).max(0.0).ceil()),
            Some(at) => line += &format!("   ·   round {} starts in {:.0} s", set.round + 1, (at - now).max(0.0).ceil()),
            None => {}
        }
        Some(line)
    }

    pub(super) fn chat_in(&mut self, from: u64, text: &str, _now: f64) {
        let Some(text) = casual::clean_chat(text) else { return };
        let Some(name) = self.online.members().iter().find(|m| m.id == from).map(|m| m.name.clone()) else { return };
        self.chat_push(ChatLine { from, name, text });
        // Not mid-race: a chime there would break concentration.
        if !matches!(self.screen, Screen::Racing) {
            self.ui_sound(UiSound::ChatReceive, 1.0);
        }
    }

    /// A lobby notice in the chat ("Marta joined"), in casual lobbies.
    pub(super) fn chat_system(&mut self, text: &str, _now: f64) {
        if self.is_casual() {
            self.chat_push(ChatLine { from: 0, name: String::new(), text: text.to_string() });
        }
    }

    fn chat_push(&mut self, line: ChatLine) {
        self.casual.chat.push(line);
        let over = self.casual.chat.len().saturating_sub(CHAT_KEEP);
        self.casual.chat.drain(..over);
    }

    fn chat_send(&mut self) {
        let input = std::mem::take(&mut self.casual.chat_input);
        let Some(text) = casual::clean_chat(&input) else { return };
        self.online.send(&Msg::Chat { text: text.clone() }, true);
        self.ui_sound(UiSound::ChatSend, 1.0);
        let me = self.online.me();
        self.chat_push(ChatLine { from: me, name: self.username.clone(), text });
    }

    /// Players as the list shows them: by last round, newcomers last.
    pub(super) fn casual_ranked(&self) -> Vec<online::Member> {
        let mut ranked = self.online.members().to_vec();
        ranked.sort_by(|a, b| b.last.unwrap_or(-1.0).total_cmp(&a.last.unwrap_or(-1.0)));
        ranked
    }

    pub(super) fn casual_nav(&mut self, n: Nav, now: f64) {
        let options = self.casual.ballot.as_ref().map_or(0, |(b, _)| b.options.len());
        let players = self.casual_ranked();
        // One list for j / k: the vote's options, then the players.
        if options == 0 {
            self.casual.on_players = true;
        }
        match n {
            // Esc goes home; you stay in the lobby (x leaves).
            Nav::Back => self.go_home(now),
            Nav::Down | Nav::Up => {
                let down = n == Nav::Down;
                let c = &mut self.casual;
                match (c.on_players, down) {
                    (false, true) if c.sel + 1 < options => c.sel += 1,
                    (false, true) => (c.on_players, c.player) = (true, 0),
                    (false, false) if c.sel > 0 => c.sel -= 1,
                    (false, false) => (c.on_players, c.player) = (true, players.len().saturating_sub(1)),
                    (true, true) if c.player + 1 < players.len() => c.player += 1,
                    (true, false) if c.player > 0 => c.player -= 1,
                    (true, true) if options > 0 => (c.on_players, c.sel) = (false, 0),
                    (true, false) if options > 0 => (c.on_players, c.sel) = (false, options - 1),
                    (true, true) => c.player = 0,
                    (true, false) => c.player = players.len().saturating_sub(1),
                }
                self.ui_sound(UiSound::Move, if down { 0.97 } else { 1.03 });
            }
            Nav::Activate if self.casual.on_players => {
                if let Some(m) = players.get(self.casual.player.min(players.len().saturating_sub(1))) {
                    self.view_profile(m.id, now);
                }
            }
            Nav::Activate if options > 0 => self.casual_vote(self.casual.sel, now),
            Nav::Shortcut(key, m) if !m.ctrl && !m.alt && !m.command => match key {
                egui::Key::T => self.casual.chat_focus = true,
                egui::Key::X => self.ask_leave_lobby(now),
                egui::Key::P if self.casual.on_players => {
                    if let Some(m) = players.get(self.casual.player) {
                        self.view_profile(m.id, now);
                    }
                }
                _ => {
                    if let Some(i) = number_index(key).filter(|&i| i < options) {
                        self.casual.on_players = false;
                        self.casual_vote(i, now);
                    }
                }
            },
            _ => {}
        }
    }

    pub(super) fn casual_screen(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = self.pal().clone();
        ui.add_space(12.0);
        let members = self.online.members().to_vec();
        let avatars: HashMap<u64, egui::TextureId> = self.avatars.iter().map(|(k, v)| (*k, v.id())).collect();
        let me = self.online.me();
        let ballot = self.casual.ballot.clone();
        let status = self.casual_status(&members, now);

        // ---- header: where the cycle is (Vote · Round 1 · 2 · 3)
        let phase = match (&ballot, &self.casual.set, self.casual.next) {
            (Some(_), _, _) => 0,
            (None, Some((set, _)), Some(_)) if !set.is_last() => set.round as usize + 1,
            (None, Some((set, _)), None) => set.round as usize,
            _ => 0,
        };
        let steps: Vec<String> = std::iter::once(format!("{} Vote", icon::CHECK_SQUARE))
            .chain((1..=casual::ROUNDS).map(|r| if r == 1 { "Round 1".to_string() } else { r.to_string() }))
            .collect();
        let line = format!("{} of {} racers · vote a mode, race it {} rounds, vote again · no rating", members.len(), online::MAX_MEMBERS, casual::ROUNDS);
        let crumbs = [(icon::HOUSE, "Home"), (Group::Multiplayer.glyph(), "Multiplayer"), (Group::Casual.glyph(), "Casual lobby")];
        let crumb = page_header(ui, &pal, &crumbs, &line, |ui| phase_stepper(ui, &pal, &steps, phase));

        // ---- action bar: one primary that names what enter does
        let mine = members.iter().find(|m| m.id == me).and_then(|m| m.vote.clone());
        let mut bar = Bar { back: Some((icon::SIGN_OUT, "Leave lobby", "x")), ..Default::default() };
        bar.hints = vec![("1-3", "vote"), ("j k", "move"), ("t", "chat"), ("esc", "home")];
        let mut primary_label = String::new();
        let alone = members.len() < 2;
        let ranked = self.casual_ranked();
        let on_players = self.casual.on_players || ballot.is_none();
        let picked = ranked.get(self.casual.player.min(ranked.len().saturating_sub(1))).map(|m| (m.id, m.name.clone()));
        let picked_id = picked.as_ref().filter(|_| on_players).map(|p| p.0);
        if on_players {
            if let Some((id, name)) = &picked {
                primary_label = if *id == me { "Your stats".into() } else { format!("{name}'s profile") };
            }
            bar.status = if alone { "Waiting for a second racer".into() } else { status.0.clone() };
        } else if let Some((b, ends)) = &ballot {
            let sel = self.casual.sel.min(b.options.len().saturating_sub(1));
            let my_vote = mine.as_ref().filter(|(id, _)| *id == b.id).map(|(_, m)| m.clone());
            let target = GameMode::from_id(&b.options[sel]).unwrap_or(GameMode::Classic);
            match &my_vote {
                Some(v) if *v == b.options[sel] => bar.status = format!("Round 1 in {:.0} s", (ends - now).max(0.0).ceil()),
                Some(_) => primary_label = format!("Change vote to {}", target.label()),
                None => primary_label = format!("Vote {}", target.label()),
            }
            if !primary_label.is_empty() {
                bar.status = "Round 1 starts when the vote ends".into();
            }
            if alone {
                bar.status = "The vote ends once a second racer joins".into();
            }
        } else {
            bar.status = status.0.clone();
        }
        if !primary_label.is_empty() {
            bar.primary = Some((if on_players { icon::USER } else { icon::CHECK }, primary_label.as_str(), "enter"));
        }
        let vote_sel = (!on_players).then_some(self.casual.sel);
        let mut row_click: Option<(usize, bool)> = None;

        let mut vote = None;
        let mut send = false;
        let hit = page_with_bar(ui, &pal, &bar, |ui| {
            let avail = ui.available_size();
            if avail.x >= size::NARROW {
                let gap = 24.0;
                let right_w = size::SIDE + 40.0;
                let left_w = avail.x - gap - right_w;
                let body_h = avail.y - 8.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(Vec2::new(left_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        send = self.chat_card(ui, &pal, body_h);
                    });
                    ui.add_space(gap);
                    ui.allocate_ui_with_layout(Vec2::new(right_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        egui::ScrollArea::vertical().id_salt("casual_side").auto_shrink([false, false]).show(ui, |ui| {
                            // While a vote runs it's the timed thing, so it goes first.
                            if ballot.is_some() {
                                vote = vote_card(ui, &pal, &members, me, &avatars, ballot.as_ref(), vote_sel, &status, now);
                                ui.add_space(14.0);
                                if let Some(c) = players_card(ui, &pal, &ranked, me, &avatars, ballot.as_ref().map(|b| &b.0), self.history.level().0, picked_id) {
                                    row_click = Some(c);
                                }
                            } else {
                                if let Some(c) = players_card(ui, &pal, &ranked, me, &avatars, None, self.history.level().0, picked_id) {
                                    row_click = Some(c);
                                }
                                ui.add_space(14.0);
                                vote = vote_card(ui, &pal, &members, me, &avatars, None, vote_sel, &status, now);
                            }
                        });
                    });
                });
            } else {
                // Narrow: the timed thing first, then people, then chat.
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    vote = vote_card(ui, &pal, &members, me, &avatars, ballot.as_ref(), vote_sel, &status, now);
                    ui.add_space(14.0);
                    if let Some(c) = players_card(ui, &pal, &ranked, me, &avatars, ballot.as_ref().map(|b| &b.0), self.history.level().0, picked_id) {
                                    row_click = Some(c);
                                }
                    ui.add_space(14.0);
                    send = self.chat_card(ui, &pal, 300.0);
                });
            }
        });

        if send {
            self.chat_send();
        }
        if let Some(i) = vote {
            self.casual_vote(i, now);
        }
        if let Some((i, open)) = row_click {
            self.casual.on_players = true;
            self.casual.player = i;
            if open {
                self.casual_nav(Nav::Activate, now);
            } else {
                self.ui_sound(UiSound::Move, 1.0);
            }
        }
        match hit {
            Some(BarHit::Primary) => self.casual_nav(Nav::Activate, now),
            Some(BarHit::Back) => self.ask_leave_lobby(now),
            _ => {}
        }
        match crumb {
            Some(0) => self.go_home(now),
            Some(1) => self.open_play(Group::Multiplayer, now),
            _ => {}
        }
    }

    /// What the vote card says when no vote is open.
    fn casual_status(&self, members: &[online::Member], now: f64) -> (String, String) {
        let racing_here = self.net.as_ref().is_some_and(|n| n.set.is_some() && !n.quit && !self.race.is_finished());
        if let Some(at) = self.casual.next {
            let secs = (at - now).max(0.0).ceil();
            return match &self.casual.set {
                Some((set, mode)) if !set.is_last() => (format!("Round {} of {} starts in {secs:.0} s", set.round + 1, casual::ROUNDS), format!("{} again. Get ready.", mode.label())),
                _ => (format!("The next vote opens in {secs:.0} s"), "That was the last round of this mode.".into()),
            };
        }
        if let Some((round, mode)) = self.online.lobby_value("phase").as_deref().and_then(casual::parse_phase) {
            let mode = GameMode::from_id(&mode).unwrap_or(GameMode::Classic);
            let what = format!("Round {round} of {}: {} in progress", casual::ROUNDS, mode.label());
            let you = if racing_here { "You're racing it." } else { "You'll race the next round." };
            return (what, you.into());
        }
        if members.len() < 2 {
            return ("Waiting for another racer to join".into(), "The vote opens as soon as someone's here.".into());
        }
        ("The vote opens in a moment".into(), String::new())
    }

    /// The chat: recent lines and a box to type in. True when a line should be sent.
    fn chat_card(&mut self, ui: &mut egui::Ui, pal: &Palette, height: f32) -> bool {
        let mut send = false;
        let me = self.online.me();
        widgets::card(pal).inner_margin(Margin::same(18)).show_glass(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((height - 36.0).max(120.0));
            ui.horizontal(|ui| {
                widgets::section_label(ui, pal, icon::CHAT_CIRCLE, "Chat");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{} here", self.online.members().len())).size(size::CAPTION).color(pal.text_dim.color()));
                });
            });
            let lines_h = (height - 36.0 - 76.0).max(60.0);
            let content_id = egui::Id::unique("casual_chat_h");
            let content_h = ui.ctx().data(|d| d.get_temp::<f32>(content_id)).unwrap_or(0.0);
            egui::ScrollArea::vertical()
                .id_salt("casual_chat")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(lines_h)
                .show(ui, |ui| {
                    // Lines sit at the bottom, by the input, like any chat.
                    ui.add_space((lines_h - content_h - 8.0).max(0.0));
                    let top = ui.cursor().top();
                    if self.casual.chat.is_empty() {
                        ui.label(egui::RichText::new("No messages yet. Say hi.").size(size::SMALL).color(pal.text_dim.color()));
                    }
                    for line in &self.casual.chat {
                        let mut job = LayoutJob::default();
                        let font = FontId::proportional(size::BODY);
                        if line.from == 0 {
                            job.append(&format!("· {}", line.text), 0.0, egui::TextFormat::simple(font, pal.text_dim.color()));
                        } else {
                            let color = if line.from == me { pal.accent.color() } else { pal.text.color() };
                            job.append(&line.name, 0.0, egui::TextFormat::simple(font.clone(), color));
                            job.append(&format!("  {}", line.text), 0.0, egui::TextFormat::simple(font, pal.text.color().gamma_multiply(0.85)));
                        }
                        job.wrap.max_width = ui.available_width();
                        ui.label(job);
                    }
                    let h = ui.cursor().top() - top;
                    ui.ctx().data_mut(|d| d.insert_temp(content_id, h));
                });
            ui.add_space(8.0);
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.casual.chat_input)
                    .hint_text("t  Say something")
                    .char_limit(casual::MAX_CHAT)
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.casual.chat_focus) {
                edit.request_focus();
            }
            // Enter sends and keeps the box focused, so the next keys stay chat;
            // only Esc (or clicking away) hands the keys back to the lobby.
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                send = true;
                self.casual.chat_focus = true;
            }
        });
        send
    }
}

/// An avatar: their Steam picture, or initials.
fn face(painter: &egui::Painter, rect: Rect, m: &online::Member, i: usize, avatars: &HashMap<u64, egui::TextureId>, pal: &Palette) {
    match avatars.get(&m.id) {
        Some(tex) => widgets::avatar_image(painter, rect, *tex),
        None => {
            let initials: String = m.name.chars().take(2).collect::<String>().to_uppercase();
            widgets::avatar(painter, rect, &initials, pal, i);
        }
    }
}

/// Everyone in the lobby, ranked by last round: place, speed and what they
/// voted. Newcomers who haven't raced here yet come last.
/// Returns a clicked row: (index, it was already selected).
#[allow(clippy::too_many_arguments)]
fn players_card(
    ui: &mut egui::Ui,
    pal: &Palette,
    ranked: &[online::Member],
    me: u64,
    avatars: &HashMap<u64, egui::TextureId>,
    ballot: Option<&casual::Ballot>,
    my_level: u32,
    selected: Option<u64>,
) -> Option<(usize, bool)> {
    let dim = pal.text_dim.color();
    let members = ranked;
    let mut clicked = None;
    widgets::card(pal).inner_margin(Margin::same(10)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            widgets::section_label(ui, pal, icon::USERS_THREE, "Players");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("last round").size(size::CAPTION).color(dim));
            });
        });
        let mut place = 0;
        for (i, m) in ranked.iter().enumerate() {
            let voted = ballot.and_then(|b| m.vote.as_ref().filter(|(id, _)| *id == b.id)).and_then(|(_, mode)| GameMode::from_id(mode));
            let lead = match m.last {
                Some(_) => {
                    place += 1;
                    ordinal(place)
                }
                None => "–".into(),
            };
            let mut tags = Vec::new();
            if m.id == me {
                tags.push(("you".to_string(), false));
            }
            if m.last.is_none() {
                tags.push(("new".to_string(), false));
            }
            let row = PlayerRow {
                id: m.id,
                name: &m.name,
                avatar: avatars.get(&m.id).copied(),
                level: if m.id == me { Some(my_level) } else { m.level },
                lead: Some(lead),
                tags,
                value: m.last.map(|w| (format!("{w:.0}"), "wpm")),
                trailing: Some(voted.map_or(icon::DOT_OUTLINE, |v| v.glyph())),
                you: m.id == me,
                selected: selected == Some(m.id),
                height: 46.0,
                ..Default::default()
            };
            let hit = player_row(ui, pal, &row);
            if selected == Some(m.id) {
                ui.scroll_to_rect(hit.row.rect, None);
            }
            if hit.row.clicked() {
                clicked = Some((i, selected == Some(m.id)));
            }
        }
        let open = online::MAX_MEMBERS as usize - members.len().min(online::MAX_MEMBERS as usize);
        let new: Vec<&str> = members.iter().filter(|m| m.last.is_none() && m.id != me).map(|m| m.name.as_str()).collect();
        let mut foot = format!("{open} open seats");
        if new.len() == 1 {
            foot += &format!(" · {} hasn't raced here yet", new[0]);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(foot).size(size::CAPTION).color(dim));
        });
    });
    clicked
}

/// The vote: a clock bar on top, then slim options, each with a thin share
/// bar and its voters' pictures. Keyboard selection is the accent outline;
/// your vote is a "✓ your vote" line and a soft inner edge.
/// Without an open vote, `status` (a title and a line) says what's happening.
#[allow(clippy::too_many_arguments)]
fn vote_card(
    ui: &mut egui::Ui,
    pal: &Palette,
    members: &[online::Member],
    me: u64,
    avatars: &HashMap<u64, egui::TextureId>,
    ballot: Option<&(casual::Ballot, f64)>,
    sel: Option<usize>,
    status: &(String, String),
    now: f64,
) -> Option<usize> {
    let dim = pal.text_dim.color();
    let mut clicked = None;
    widgets::card(pal).inner_margin(Margin::same(16)).show_glass(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            widgets::section_label(ui, pal, icon::CHECK_SQUARE, "Next mode");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} rounds each", casual::ROUNDS)).size(size::CAPTION).color(dim));
            });
        });
        let Some((ballot, ends)) = ballot else {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(format!("{}  {}", icon::HOURGLASS, status.0)).size(size::HEADING).color(pal.text.color()));
            if !status.1.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&status.1).size(size::SMALL).color(dim));
            }
            return;
        };
        // The clock, where the eye starts. Alone, it waits.
        let left = (ends - now).max(0.0);
        if members.len() < 2 {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icon::HOURGLASS).size(size::BODY).color(pal.accent.color()));
                ui.label(egui::RichText::new("Waiting for a second racer: the clock starts when someone joins").size(size::SMALL).color(dim));
            });
        } else {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("vote ends").size(size::SMALL).color(dim));
            let secs = left.ceil() as u32;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{}:{:02}", secs / 60, secs % 60)).size(size::TITLE).color(pal.text.color()));
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 4.0), Sense::hover());
                ui.painter().rect_filled(bar, 2.0, pal.text.alpha(0.08));
                let frac = (left / casual::VOTE).clamp(0.0, 1.0) as f32;
                ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())), 2.0, pal.accent.color());
            });
        });
        }
        ui.add_space(6.0);
        let votes: Vec<(u32, String)> = members.iter().filter_map(|m| m.vote.clone()).collect();
        let counts = ballot.counts(&votes);
        let total = members.len().max(1) as f32;
        let mine = members.iter().find(|m| m.id == me).and_then(|m| m.vote.as_ref()).filter(|(id, _)| *id == ballot.id).map(|(_, m)| m.clone());
        for (i, option) in ballot.options.iter().enumerate() {
            let mode = GameMode::from_id(option).unwrap_or(GameMode::Classic);
            let voted = mine.as_deref() == Some(option.as_str());
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::click());
            let ctx = ui.ctx();
            let hover = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.1);
            let t = ctx.animate_bool_with_time(egui::Id::unique(("casual_vote_sel", i)), Some(i) == sel, 0.12);
            let share = ctx.animate_value_with_time(egui::Id::unique(("casual_vote_share", ballot.id, i)), counts[i] as f32 / total, 0.25);
            let painter = ui.painter();
            painter.rect_filled(rect, 11.0, pal.text.alpha(0.03));
            if voted {
                // Your vote: a soft inner edge, not the selection outline.
                painter.rect_stroke(rect.shrink(1.0), 10.0, Stroke::new(1.0, pal.accent.alpha(0.45)), StrokeKind::Inside);
            }
            widgets::highlight(painter, rect, 11.0, hover, t, pal);
            paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 24.0, rect.center().y - 4.0), Vec2::splat(24.0)), mode.glyph(), size::ICON + 1.0, pal.accent.color());
            let x = rect.left() + 46.0;
            let label_y = if voted { rect.center().y - 12.0 } else { rect.center().y - 4.0 };
            painter.text(Pos2::new(x, label_y), Align2::LEFT_CENTER, mode.label(), FontId::proportional(size::BODY + 1.0), pal.text.color());
            if voted {
                painter.text(Pos2::new(x, rect.center().y + 5.0), Align2::LEFT_CENTER, format!("{} your vote", icon::CHECK), FontId::proportional(size::CAPTION), dim);
            }
            // Right: voters, count, key.
            let cap = key_badge(painter, Pos2::new(rect.right() - 12.0, rect.center().y - 4.0), Align2::RIGHT_CENTER, NUMBER_KEYS[i], pal);
            let n = counts[i];
            let num = painter.text(Pos2::new(cap.left() - 10.0, rect.center().y - 4.0), Align2::RIGHT_CENTER, n.to_string(), FontId::proportional(size::LABEL), if n > 0 { pal.text.color() } else { dim });
            let voters: Vec<(usize, &online::Member)> =
                members.iter().enumerate().filter(|(_, m)| m.vote.as_ref().is_some_and(|(id, v)| *id == ballot.id && v == option)).collect();
            for (k, (idx, m)) in voters.iter().take(5).enumerate() {
                let c = Pos2::new(num.left() - 16.0 - 14.0 * k as f32, rect.center().y - 4.0);
                let r = Rect::from_center_size(c, Vec2::splat(18.0));
                painter.circle_filled(c, 10.5, pal.card.color());
                face(painter, r, m, *idx, avatars, pal);
            }
            // Thin share bar along the bottom.
            let track = Rect::from_min_max(Pos2::new(x, rect.bottom() - 9.0), Pos2::new(rect.right() - 12.0, rect.bottom() - 6.0));
            painter.rect_filled(track, 1.5, pal.text.alpha(0.07));
            painter.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * share, track.height())), 1.5, pal.accent.color());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
            ui.add_space(6.0);
        }
        ui.label(egui::RichText::new("Change your vote any time. Ties are settled at random.").size(size::CAPTION).color(dim));
    });
    clicked
}
